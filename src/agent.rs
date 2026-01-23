use anyhow::Result;
use async_openai::{
    config::OpenAIConfig,
    types::{
        ChatCompletionRequestMessage, ChatCompletionRequestSystemMessageArgs,
        ChatCompletionRequestUserMessageArgs, ChatCompletionRequestAssistantMessageArgs,
        ChatCompletionRequestToolMessageArgs, ChatCompletionTool, ChatCompletionToolType,
        CreateChatCompletionRequestArgs, FunctionObjectArgs,
    },
    Client,
};
use chrono::Local;
use colored::Colorize;
use futures::StreamExt;
use serde_json::json;
use std::env;
use std::fs;
use tiktoken_rs::cl100k_base;
use tokio::time::{sleep, Duration};

use crate::tools::execute_tool;
use crate::mcp::McpManager;
use crate::settings::Settings;

// Maximum tool output size before truncation (10KB industry standard)
const MAX_TOOL_OUTPUT_BYTES: usize = 10_000;

// Retry configuration for rate limiting (429 errors)
const MAX_RETRIES: u32 = 5;
const BASE_DELAY_MS: u64 = 1000; // Start with 1 second
const MAX_DELAY_MS: u64 = 32000; // Cap at 32 seconds

pub struct Agent {
    client: Client<OpenAIConfig>,
    model: String,
    messages: Vec<ChatCompletionRequestMessage>,
    tools: Vec<ChatCompletionTool>,
    mcp_manager: Option<McpManager>,
}

impl Agent {
    /// Truncate tool output using head+tail approach if it exceeds max size
    fn truncate_tool_output(output: &str) -> String {
        let output_bytes = output.as_bytes();

        if output_bytes.len() <= MAX_TOOL_OUTPUT_BYTES {
            return output.to_string();
        }

        let head_size = MAX_TOOL_OUTPUT_BYTES / 2;
        let tail_size = MAX_TOOL_OUTPUT_BYTES / 2;
        let removed_bytes = output_bytes.len() - MAX_TOOL_OUTPUT_BYTES;

        // Find safe UTF-8 boundaries for head
        let head_end = std::cmp::min(head_size, output.len());
        let head = match output.get(..head_end) {
            Some(s) => s,
            None => {
                // Find the nearest valid UTF-8 boundary
                let mut end = head_end;
                while end > 0 && !output.is_char_boundary(end) {
                    end -= 1;
                }
                &output[..end]
            }
        };

        // Find safe UTF-8 boundaries for tail
        let tail_start = output.len().saturating_sub(tail_size);
        let tail = match output.get(tail_start..) {
            Some(s) => s,
            None => {
                // Find the nearest valid UTF-8 boundary
                let mut start = tail_start;
                while start < output.len() && !output.is_char_boundary(start) {
                    start += 1;
                }
                &output[start..]
            }
        };

        format!(
            "{}\n\n[... Output truncated: removed {} KB. Total size: {} KB. Consider using more specific parameters or requesting data in smaller chunks ...]\n\n{}",
            head,
            removed_bytes / 1024,
            output_bytes.len() / 1024,
            tail
        )
    }

    pub async fn new() -> Result<Self> {
        dotenvy::dotenv().ok();

        let api_key = env::var("OPENAI_API_KEY")
            .expect("OPENAI_API_KEY must be set in environment or .env file");

        let model = env::var("OPENAI_MODEL")
            .unwrap_or_else(|_| "gpt-4o".to_string());

        let config = OpenAIConfig::new().with_api_key(api_key);
        let client = Client::with_config(config);

        // Load settings
        let settings = Settings::load()?;

        // Get current working directory for environment context
        let cwd = std::env::current_dir()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| "unknown".to_string());

        // Build system message with optional README content
        let mut system_content = format!(
            "You are a helpful AI assistant with access to tools and commands.

ENVIRONMENT CONTEXT:
- Current working directory: {}
- OS: {}",
            cwd,
            std::env::consts::OS
        );

        // Include README.md if enabled in settings
        if settings.include_readme_in_context {
            if let Some(readme_content) = Settings::read_readme() {
                system_content.push_str("\n\nPROJECT CONTEXT (from README.md):\n");
                system_content.push_str(&readme_content);
            }
        }

        system_content.push_str("\n\nPRINCIPLES:\n");
        system_content.push_str("- Be proactive: use available tools to gather information instead of asking the user\n");
        system_content.push_str("- Choose the most appropriate tool for each task based on tool descriptions\n");
        system_content.push_str("- Be concise but thorough");

        let system_message = ChatCompletionRequestSystemMessageArgs::default()
            .content(system_content)
            .build()?
            .into();

        // Initialize MCP manager and discover tools
        let mut mcp_manager = McpManager::new()?;
        let mut tools = Self::register_tools();

        if mcp_manager.has_servers() {
            println!("{}", "🔌 Loading MCP tools...".bright_cyan());
            match mcp_manager.discover_tools().await {
                Ok(mcp_tools) => {
                    let count = mcp_tools.len();
                    if count > 0 {
                        println!("{} {} MCP tool{} loaded\n",
                            "✓".green(),
                            count,
                            if count == 1 { "" } else { "s" }
                        );
                    }
                    tools.extend(mcp_tools);
                }
                Err(e) => {
                    eprintln!("{} Failed to load MCP tools: {}\n", "⚠".yellow(), e);
                }
            }
        }

        Ok(Self {
            client,
            model,
            messages: vec![system_message],
            tools,
            mcp_manager: Some(mcp_manager),
        })
    }

    fn register_tools() -> Vec<ChatCompletionTool> {
        vec![
            ChatCompletionTool {
                r#type: ChatCompletionToolType::Function,
                function: FunctionObjectArgs::default()
                    .name("execute_shell_command")
                    .description("Execute a shell command using zsh. Supports standard commands (ls, cat, git, etc.) and zsh features (extended globbing like **/*.rs, brace expansion, etc.).")
                    .parameters(json!({
                        "type": "object",
                        "properties": {
                            "command": {
                                "type": "string",
                                "description": "The shell command to execute"
                            }
                        },
                        "required": ["command"]
                    }))
                    .build()
                    .unwrap(),
            },
            ChatCompletionTool {
                r#type: ChatCompletionToolType::Function,
                function: FunctionObjectArgs::default()
                    .name("spawn_subagent")
                    .description("Delegate a complex task to a fresh sub-agent with its own context. Use this for: multi-step code changes, refactoring tasks, implementing new features, or any work requiring focused attention. The sub-agent has access to all your MCP tools (filesystem, search, etc.) and will work autonomously to complete the task.")
                    .parameters(json!({
                        "type": "object",
                        "properties": {
                            "task_description": {
                                "type": "string",
                                "description": "Clear, detailed description of what the sub-agent should accomplish. Include context, requirements, and success criteria."
                            },
                            "context": {
                                "type": "string",
                                "description": "Optional additional context like relevant file paths, design decisions, or constraints"
                            }
                        },
                        "required": ["task_description"]
                    }))
                    .build()
                    .unwrap(),
            },
        ]
    }

    /// Execute a complete chat request with exponential backoff retry on rate limits
    /// Returns (assistant_message, tool_calls) tuple
    async fn execute_chat_request_with_retry(&mut self) -> Result<(String, Vec<(String, String, String)>)> {
        let mut retry_count = 0;
        
        loop {
            let request = CreateChatCompletionRequestArgs::default()
                .model(&self.model)
                .messages(self.messages.clone())
                .tools(self.tools.clone())
                .stream(true)
                .build()?;

            match self.client.chat().create_stream(request).await {
                Ok(mut stream) => {
                    // Stream created successfully, now process it
                    let mut assistant_message = String::new();
                    let mut tool_calls = Vec::new();
                    let mut current_tool_call: Option<(String, String, String)> = None;

                    print!("{}", "Assistant: ".bright_cyan().bold());

                    // Process stream with error handling
                    let stream_result: Result<()> = async {
                        while let Some(result) = stream.next().await {
                            let response = result.map_err(|e| anyhow::anyhow!("Stream error: {}", e))?;

                            if let Some(choice) = response.choices.first() {
                                // Handle content (text response)
                                if let Some(content) = &choice.delta.content {
                                    print!("{}", content);
                                    assistant_message.push_str(content);
                                }

                                // Handle tool calls
                                if let Some(calls) = &choice.delta.tool_calls {
                                    for call in calls {
                                        if let Some(id) = &call.id {
                                            if let Some((prev_id, prev_name, prev_args)) = current_tool_call.take() {
                                                tool_calls.push((prev_id, prev_name, prev_args));
                                            }
                                            current_tool_call = Some((
                                                id.clone(),
                                                call.function.as_ref().and_then(|f| f.name.clone()).unwrap_or_default(),
                                                String::new(),
                                            ));
                                        }

                                        if let Some(function) = &call.function {
                                            if let Some(args) = &function.arguments {
                                                if let Some((_, _, ref mut current_args)) = current_tool_call {
                                                    current_args.push_str(args);
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        Ok(())
                    }.await;

                    // Check if stream processing failed
                    match stream_result {
                        Ok(_) => {
                            // Stream completed successfully
                            if let Some((id, name, args)) = current_tool_call {
                                tool_calls.push((id, name, args));
                            }
                            println!(); // Newline after streaming
                            return Ok((assistant_message, tool_calls));
                        }
                        Err(e) => {
                            // Stream failed - check if it's a rate limit error
                            let is_rate_limit = e.to_string().contains("429") || 
                                               e.to_string().contains("Too Many Requests");
                            
                            if is_rate_limit && retry_count < MAX_RETRIES {
                                let delay = std::cmp::min(
                                    BASE_DELAY_MS * 2_u64.pow(retry_count),
                                    MAX_DELAY_MS
                                );
                                
                                println!("\n{} Rate limit hit (429). Retrying in {}s... ({}/{})",
                                    "⚠".yellow(),
                                    delay / 1000,
                                    retry_count + 1,
                                    MAX_RETRIES
                                );
                                
                                sleep(Duration::from_millis(delay)).await;
                                retry_count += 1;
                                continue; // Retry entire request
                            } else {
                                // Not retryable or max retries exceeded
                                if retry_count >= MAX_RETRIES {
                                    return Err(anyhow::anyhow!(
                                        "Max retries ({}) exceeded after rate limiting. Error: {}", 
                                        MAX_RETRIES, 
                                        e
                                    ));
                                }
                                return Err(e);
                            }
                        }
                    }
                }
                Err(e) => {
                    // Stream creation failed - check if rate limit
                    let is_rate_limit = e.to_string().contains("429") || 
                                       e.to_string().contains("Too Many Requests");
                    
                    if is_rate_limit && retry_count < MAX_RETRIES {
                        let delay = std::cmp::min(
                            BASE_DELAY_MS * 2_u64.pow(retry_count),
                            MAX_DELAY_MS
                        );
                        
                        println!("\n{} Rate limit hit (429). Retrying in {}s... ({}/{})",
                            "⚠".yellow(),
                            delay / 1000,
                            retry_count + 1,
                            MAX_RETRIES
                        );
                        
                        sleep(Duration::from_millis(delay)).await;
                        retry_count += 1;
                    } else {
                        if retry_count >= MAX_RETRIES {
                            return Err(anyhow::anyhow!(
                                "Max retries ({}) exceeded after rate limiting. Error: {}", 
                                MAX_RETRIES, 
                                e
                            ));
                        }
                        return Err(e.into());
                    }
                }
            }
        }
    }

    pub async fn chat(&mut self, user_message: &str) -> Result<()> {
        // Add user message
        let message = ChatCompletionRequestUserMessageArgs::default()
            .content(user_message)
            .build()?
            .into();
        self.messages.push(message);

        loop {
            // Execute chat request with retry logic (covers both creation and streaming errors)
            let (assistant_message, tool_calls) = self.execute_chat_request_with_retry().await?;

            // If we have tool calls, execute them
            if !tool_calls.is_empty() {
                // Add assistant message with tool calls to history
                let mut assistant_msg = ChatCompletionRequestAssistantMessageArgs::default();

                let tool_calls_objs: Vec<_> = tool_calls.iter().map(|(id, name, args)| {
                    async_openai::types::ChatCompletionMessageToolCall {
                        id: id.clone(),
                        r#type: async_openai::types::ChatCompletionToolType::Function,
                        function: async_openai::types::FunctionCall {
                            name: name.clone(),
                            arguments: args.clone(),
                        },
                    }
                }).collect();

                let msg = assistant_msg.tool_calls(tool_calls_objs).build()?.into();
                self.messages.push(msg);

                // Execute each tool
                for (id, name, args) in tool_calls {
                    println!("\n{} {} with args: {}",
                        "🔧 Calling tool:".yellow().bold(),
                        name.bright_yellow(),
                        args.bright_black()
                    );

                    // Check if this is an MCP tool or a built-in tool
                    let result = if let Some(ref mcp_manager) = self.mcp_manager {
                        if mcp_manager.handles_tool(&name) {
                            // MCP tool - route to MCP manager
                            let args_value: serde_json::Value = serde_json::from_str(&args)
                                .unwrap_or(serde_json::json!({}));
                            match mcp_manager.execute_tool(&name, &args_value).await {
                                Ok(output) => {
                                    println!("{} {}", "✓ Result:".green().bold(), output.bright_black());
                                    output
                                }
                                Err(e) => {
                                    let error_msg = format!("Error: {}", e);
                                    println!("{} {}", "✗ Error:".red().bold(), error_msg.bright_red());
                                    error_msg
                                }
                            }
                        } else {
                            // Built-in tool
                            match execute_tool(&name, &args).await {
                                Ok(output) => {
                                    println!("{} {}", "✓ Result:".green().bold(), output.bright_black());
                                    output
                                }
                                Err(e) => {
                                    let error_msg = format!("Error: {}", e);
                                    println!("{} {}", "✗ Error:".red().bold(), error_msg.bright_red());
                                    error_msg
                                }
                            }
                        }
                    } else {
                        // No MCP manager - use built-in tools only
                        match execute_tool(&name, &args).await {
                            Ok(output) => {
                                println!("{} {}", "✓ Result:".green().bold(), output.bright_black());
                                output
                            }
                            Err(e) => {
                                let error_msg = format!("Error: {}", e);
                                println!("{} {}", "✗ Error:".red().bold(), error_msg.bright_red());
                                error_msg
                            }
                        }
                    };

                    // Truncate large tool outputs before sending to model
                    let truncated_result = Self::truncate_tool_output(&result);

                    // Add tool result (success or error) to messages
                    // The model will see the error and can decide how to recover
                    let tool_msg = ChatCompletionRequestToolMessageArgs::default()
                        .content(truncated_result)
                        .tool_call_id(id)
                        .build()?
                        .into();
                    self.messages.push(tool_msg);
                }

                // Continue the loop to get assistant's response to tool results
                continue;
            } else {
                // No tool calls, add assistant message and break
                if !assistant_message.is_empty() {
                    let msg = ChatCompletionRequestAssistantMessageArgs::default()
                        .content(assistant_message)
                        .build()?
                        .into();
                    self.messages.push(msg);
                }
                break;
            }
        }

        Ok(())
    }

    pub fn show_context_info(&self) -> Result<()> {
        let bpe = cl100k_base()?;
        let mut total_tokens = 0;

        println!("\n{}", "📊 Context Information".bright_cyan().bold());
        println!("{}", "─".repeat(50).bright_black());

        for (i, msg) in self.messages.iter().enumerate() {
            // Estimate tokens for this message
            let msg_json = serde_json::to_string(&msg)?;
            let tokens = bpe.encode_with_special_tokens(&msg_json);
            total_tokens += tokens.len();

            // Get role for display
            let role = match msg {
                ChatCompletionRequestMessage::System(_) => "System",
                ChatCompletionRequestMessage::User(_) => "User",
                ChatCompletionRequestMessage::Assistant(_) => "Assistant",
                ChatCompletionRequestMessage::Tool(_) => "Tool",
                _ => "Unknown",
            };

            println!("{} {} {}",
                format!("{}.", i + 1).bright_black(),
                format!("{:10}", role).bright_white(),
                format!("~{} tokens", tokens.len()).bright_yellow()
            );
        }

        // Calculate tokens for tools (sent with every request!)
        let tools_json = serde_json::to_string(&self.tools)?;
        let tools_tokens = bpe.encode_with_special_tokens(&tools_json);
        total_tokens += tools_tokens.len();

        println!("{}", "─".repeat(50).bright_black());
        println!("{} {} messages + {} tools = {} tokens",
            "Total:".bright_cyan().bold(),
            self.messages.len().to_string().bright_white(),
            self.tools.len().to_string().bright_white(),
            total_tokens.to_string().bright_green().bold()
        );
        println!("  {} ~{} tokens from tool definitions",
            "↳".bright_black(),
            tools_tokens.len().to_string().bright_yellow()
        );
        println!("{} {}",
            "Model:".bright_cyan().bold(),
            self.model.bright_white()
        );

        // Rough cost estimate (gpt-4o pricing as of Jan 2025)
        let input_cost = (total_tokens as f64 / 1_000_000.0) * 2.50; // $2.50 per 1M input tokens
        println!("{} ${:.4} (input only, approximate)",
            "Est. cost:".bright_cyan().bold(),
            input_cost
        );
        println!();

        Ok(())
    }

    pub fn clear_context(&mut self) -> Result<()> {
        let message_count = self.messages.len() - 1; // Subtract system message

        // Get current working directory for environment context
        let cwd = std::env::current_dir()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| "unknown".to_string());

        // Reset to just the system message with environment context
        let system_content = format!(
            "You are a helpful AI assistant with access to tools and commands.

ENVIRONMENT CONTEXT:
- Current working directory: {}
- OS: {}

PRINCIPLES:
- Be proactive: use available tools to gather information instead of asking the user
- Choose the most appropriate tool for each task based on tool descriptions
- Be concise but thorough",
            cwd,
            std::env::consts::OS
        );

        let system_message = ChatCompletionRequestSystemMessageArgs::default()
            .content(system_content)
            .build()?
            .into();

        self.messages = vec![system_message];

        println!("{}", "🗑️  Context cleared!".bright_green().bold());
        println!("{} {} message{} removed",
            "✓".green(),
            message_count,
            if message_count == 1 { "" } else { "s" }
        );
        println!("{}", "Starting fresh with just the system message.\n".bright_black());

        Ok(())
    }

    pub fn list_tools(&self) {
        println!("\n{}", "🔧 Available Tools".bright_cyan().bold());
        println!("{}", "─".repeat(50).bright_black());

        // Built-in tools
        println!("\n{}", "Built-in Tools:".bright_yellow());
        println!("  • {}", "execute_shell_command".bright_white());

        // MCP tools
        let mcp_tool_count = self.tools.len() - 1; // Total minus built-in
        if mcp_tool_count > 0 {
            println!("\n{} ({} loaded):", "MCP Tools:".bright_yellow(), mcp_tool_count);
            for tool in &self.tools {
                let name = &tool.function.name;
                if name != "execute_shell_command" {
                    let desc = tool.function.description.as_deref().unwrap_or("");
                    println!("  • {} - {}", name.bright_white(), desc.bright_black());
                }
            }
        }

        println!("\n{} {} tool{} total\n",
            "Total:".bright_cyan().bold(),
            self.tools.len().to_string().bright_white(),
            if self.tools.len() == 1 { "" } else { "s" }
        );
    }

    pub fn preview_next_request(&self) -> Result<()> {
        let bpe = cl100k_base()?;
        
        println!("\n{}", "📋 Next LLM Request Preview".bright_cyan().bold());
        println!("{}", "─".repeat(80).bright_black());
        
        // Calculate tokens for current messages
        let mut total_tokens = 0;
        for msg in &self.messages {
            let msg_json = serde_json::to_string(&msg)?;
            let tokens = bpe.encode_with_special_tokens(&msg_json);
            total_tokens += tokens.len();
        }
        
        // Calculate tokens for tools
        let tools_json = serde_json::to_string(&self.tools)?;
        let tools_tokens = bpe.encode_with_special_tokens(&tools_json);
        total_tokens += tools_tokens.len();
        
        println!("\n{}", "System Message:".bright_yellow().bold());
        if let Some(msg) = self.messages.first() {
            match msg {
                async_openai::types::ChatCompletionRequestMessage::System(sys_msg) => {
                    let content = &sys_msg.content;
                    println!("{}", content.bright_black());
                }
                _ => println!("{}", "(No system message)".bright_black()),
            }
        }
        
        println!("\n{}", "Conversation History:".bright_yellow().bold());
        for (i, msg) in self.messages.iter().skip(1).enumerate() {
            let role = match msg {
                async_openai::types::ChatCompletionRequestMessage::User(_) => "User",
                async_openai::types::ChatCompletionRequestMessage::Assistant(_) => "Assistant",
                async_openai::types::ChatCompletionRequestMessage::Tool(_) => "Tool",
                _ => "Unknown",
            };
            
            let msg_json = serde_json::to_string(&msg)?;
            let tokens = bpe.encode_with_special_tokens(&msg_json);
            
            // Preview content (truncated)
            let preview = match msg {
                async_openai::types::ChatCompletionRequestMessage::User(user_msg) => {
                    match &user_msg.content {
                        async_openai::types::ChatCompletionRequestUserMessageContent::Text(text) => {
                            text.chars().take(100).collect::<String>()
                        }
                        _ => "[complex content]".to_string(),
                    }
                }
                async_openai::types::ChatCompletionRequestMessage::Assistant(asst_msg) => {
                    asst_msg.content.as_ref()
                        .and_then(|c| Some(c.chars().take(100).collect::<String>()))
                        .unwrap_or_else(|| "[tool calls]".to_string())
                }
                async_openai::types::ChatCompletionRequestMessage::Tool(tool_msg) => {
                    tool_msg.content.chars().take(100).collect::<String>()
                }
                _ => "(unknown)".to_string(),
            };
            
            let preview_display = if preview.len() >= 100 {
                format!("{}...", preview)
            } else {
                preview
            };
            
            println!("  {} {} {} {}",
                format!("{}.", i + 1).bright_black(),
                format!("{:10}", role).bright_white(),
                format!("~{} tokens", tokens.len()).bright_yellow(),
                preview_display.bright_black()
            );
        }
        
        println!("\n{}", "Available Tools:".bright_yellow().bold());
        println!("  {} tools ({} tokens for tool definitions)",
            self.tools.len().to_string().bright_white(),
            tools_tokens.len().to_string().bright_yellow()
        );
        for tool in &self.tools {
            println!("    • {}", tool.function.name.bright_white());
        }
        
        println!("\n{}", "─".repeat(80).bright_black());
        println!("{} {} messages + {} tools = {} tokens",
            "Total:".bright_cyan().bold(),
            self.messages.len().to_string().bright_white(),
            self.tools.len().to_string().bright_white(),
            total_tokens.to_string().bright_green().bold()
        );
        println!("{} {}",
            "Model:".bright_cyan().bold(),
            self.model.bright_white()
        );
        
        // Cost estimate
        let input_cost = (total_tokens as f64 / 1_000_000.0) * 2.50;
        println!("{} ${:.4} (input only)",
            "Est. cost:".bright_cyan().bold(),
            input_cost
        );
        
        println!("\n{}", "Note: This shows what will be sent with your NEXT message.".bright_black());
        println!("{}", "Your next user message will be added on top of this context.".bright_black());
        println!();
        
        Ok(())
    }

    pub fn save_context(&self) -> Result<()> {
        // Create logs directory if it doesn't exist
        fs::create_dir_all("logs")?;

        // Generate filename with timestamp
        let timestamp = Local::now().format("%Y%m%d_%H%M%S");
        let filename = format!("logs/conversation_{}.json", timestamp);

        // Serialize messages to JSON
        let json_output = serde_json::to_string_pretty(&self.messages)?;

        // Write to file
        fs::write(&filename, json_output)?;

        println!("{} {}", "💾 Context saved to:".bright_green().bold(), filename.bright_white());
        println!("{} {} message{} saved",
            "✓".green(),
            self.messages.len(),
            if self.messages.len() == 1 { "" } else { "s" }
        );
        println!();

        Ok(())
    }
}
