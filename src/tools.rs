use anyhow::{Result, anyhow};
use serde_json::Value;
use std::process::Command;
use colored::Colorize;

use crate::agent::Agent;

pub async fn execute_tool(name: &str, args: &str) -> Result<String> {
    let args_value: Value = serde_json::from_str(args)
        .map_err(|e| anyhow!("Failed to parse tool arguments: {}", e))?;

    match name {
        "execute_shell_command" => execute_shell_command(&args_value),
        "spawn_subagent" => spawn_subagent(&args_value).await,
        _ => Err(anyhow!("Unknown tool: {}", name)),
    }
}

fn execute_shell_command(args: &Value) -> Result<String> {
    let command = args["command"]
        .as_str()
        .ok_or_else(|| anyhow!("Missing 'command' parameter"))?;

    let output = Command::new("zsh")
        .arg("-c")
        .arg(command)
        .output()?;

    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(anyhow!("Command failed: {}", stderr))
    }
}

async fn spawn_subagent(args: &Value) -> Result<String> {
    let task_description = args["task_description"]
        .as_str()
        .ok_or_else(|| anyhow!("Missing 'task_description' parameter"))?;
    
    let context = args["context"].as_str();
    
    // Construct the full task message
    let task_message = if let Some(ctx) = context {
        format!("{}\n\nAdditional context:\n{}", task_description, ctx)
    } else {
        task_description.to_string()
    };
    
    println!("\n{}", "🤖 Spawning sub-agent with fresh context...".bright_magenta().bold());
    println!("{} {}", "Task:".bright_cyan(), task_message.bright_white());
    println!("{}", "─".repeat(80).bright_black());
    
    // Create a new agent instance (this automatically loads all MCP tools)
    let mut subagent = Agent::new().await
        .map_err(|e| anyhow!("Failed to create sub-agent: {}", e))?;
    
    // Execute the task (boxed to handle async recursion)
    Box::pin(subagent.chat(&task_message)).await
        .map_err(|e| anyhow!("Sub-agent failed: {}", e))?;
    
    println!("{}", "─".repeat(80).bright_black());
    println!("{}\n", "✓ Sub-agent completed task".bright_green().bold());
    
    // Return a summary of what the sub-agent did
    Ok("Sub-agent completed the task. The changes have been made. Check the output above for details.".to_string())
}
