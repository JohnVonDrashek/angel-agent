use anyhow::{Result, anyhow};
use async_openai::types::{ChatCompletionTool, ChatCompletionToolType, FunctionObjectArgs};
use rmcp::ServiceExt;
use rmcp::model::CallToolRequestParam;
use rmcp::transport::TokioChildProcess;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use tokio::process::Command;

#[derive(Debug, Deserialize, Serialize)]
pub struct McpConfig {
    #[serde(rename = "mcpServers")]
    pub mcp_servers: HashMap<String, McpServerConfig>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct McpServerConfig {
    pub command: String,
    pub args: Vec<String>,
    #[serde(default)]
    pub env: HashMap<String, String>,
    #[serde(default = "default_timeout")]
    pub timeout: u64,
}

fn default_timeout() -> u64 {
    60000
}

pub struct McpManager {
    config: McpConfig,
    // We'll store tool metadata to know which server handles which tool
    tool_to_server: HashMap<String, String>,
}

impl McpManager {
    pub fn new() -> Result<Self> {
        // Load mcp.json if it exists, otherwise return empty manager
        let config = if std::path::Path::new("mcp.json").exists() {
            let config_str = fs::read_to_string("mcp.json")?;
            serde_json::from_str(&config_str)?
        } else {
            McpConfig {
                mcp_servers: HashMap::new(),
            }
        };

        Ok(Self {
            config,
            tool_to_server: HashMap::new(),
        })
    }

    pub async fn discover_tools(&mut self) -> Result<Vec<ChatCompletionTool>> {
        let mut all_tools = Vec::new();

        // Collect server configs to avoid borrow checker issues
        let servers: Vec<_> = self.config.mcp_servers.iter()
            .map(|(name, config)| (name.clone(), config.clone()))
            .collect();

        for (server_name, server_config) in servers {
            // Connect to the MCP server
            match self.connect_and_list_tools(&server_name, &server_config).await {
                Ok(tools) => {
                    all_tools.extend(tools);
                }
                Err(e) => {
                    eprintln!("Warning: Failed to connect to MCP server '{}': {}", server_name, e);
                }
            }
        }

        Ok(all_tools)
    }

    async fn connect_and_list_tools(
        &mut self,
        server_name: &str,
        config: &McpServerConfig,
    ) -> Result<Vec<ChatCompletionTool>> {
        // Create command
        let mut cmd = Command::new(&config.command);
        for arg in &config.args {
            cmd.arg(arg);
        }
        for (key, value) in &config.env {
            cmd.env(key, value);
        }

        // Start the MCP server process
        let transport = TokioChildProcess::new(cmd)?;
        let service = ().serve(transport).await?;

        // List tools from the server
        let tools_response = service.list_tools(Default::default()).await?;

        // Convert MCP tools to OpenAI tool format
        let mut openai_tools = Vec::new();
        for tool in tools_response.tools {
            let tool_name = (*tool.name).to_string();

            // Store mapping of tool name to server
            self.tool_to_server
                .insert(tool_name.clone(), server_name.to_string());

            // Convert to OpenAI format
            // Convert Arc<Map> to Value
            let schema_value = serde_json::Value::Object((*tool.input_schema).clone());

            // Enhance tool descriptions based on tool type
            let base_description = tool.description.as_deref().unwrap_or("MCP tool");
            let enhanced_description = if tool_name == "pack_codebase" {
                format!("{}. PREFERRED TOOL for project exploration and 'tell me about this codebase' queries. Provides AI-optimized analysis with 70% token reduction.", base_description)
            } else if tool_name.contains("directory") || tool_name.contains("tree") || tool_name.contains("list") {
                format!("{}. For specific directory operations only. For project exploration, prefer pack_codebase. Focus on source files; exclude build artifacts (.git, target/, node_modules/, dist/, build/)", base_description)
            } else {
                base_description.to_string()
            };

            let function = FunctionObjectArgs::default()
                .name(&tool_name)
                .description(&enhanced_description)
                .parameters(schema_value)
                .build()?;

            openai_tools.push(ChatCompletionTool {
                r#type: ChatCompletionToolType::Function,
                function,
            });
        }

        // Close the connection
        service.cancel().await?;

        Ok(openai_tools)
    }

    pub async fn execute_tool(&self, tool_name: &str, arguments: &Value) -> Result<String> {
        // Find which server handles this tool
        let server_name = self
            .tool_to_server
            .get(tool_name)
            .ok_or_else(|| anyhow!("Unknown MCP tool: {}", tool_name))?;

        let server_config = self
            .config
            .mcp_servers
            .get(server_name)
            .ok_or_else(|| anyhow!("MCP server '{}' not found in config", server_name))?;

        // Connect to the server
        let mut cmd = Command::new(&server_config.command);
        for arg in &server_config.args {
            cmd.arg(arg);
        }
        for (key, value) in &server_config.env {
            cmd.env(key, value);
        }

        let transport = TokioChildProcess::new(cmd)?;
        let service = ().serve(transport).await?;

        // Execute the tool
        let result = service
            .call_tool(CallToolRequestParam {
                name: tool_name.to_string().into(),
                arguments: arguments.as_object().cloned(),
            })
            .await?;

        // Close the connection
        service.cancel().await?;

        // Format the response
        let output = if let Some(content) = result.content.first() {
            serde_json::to_string_pretty(content)?
        } else {
            "Tool executed successfully (no output)".to_string()
        };

        Ok(output)
    }

    pub fn has_servers(&self) -> bool {
        !self.config.mcp_servers.is_empty()
    }

    pub fn handles_tool(&self, tool_name: &str) -> bool {
        self.tool_to_server.contains_key(tool_name)
    }
}
