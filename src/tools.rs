use anyhow::{Result, anyhow};
use serde_json::Value;
use std::process::Command;

pub async fn execute_tool(name: &str, args: &str) -> Result<String> {
    let args_value: Value = serde_json::from_str(args)
        .map_err(|e| anyhow!("Failed to parse tool arguments: {}", e))?;

    match name {
        "execute_shell_command" => execute_shell_command(&args_value),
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
