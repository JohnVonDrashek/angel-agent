mod agent;
mod tools;
mod mcp;
mod settings;

use agent::Agent;
use anyhow::Result;
use colored::Colorize;
use rustyline::completion::{Completer, Pair};
use rustyline::error::ReadlineError;
use rustyline::highlight::Highlighter;
use rustyline::hint::Hinter;
use rustyline::validate::Validator;
use rustyline::{Context, Editor, Helper};
use rustyline::{Cmd, EventContext, KeyCode, KeyEvent, Modifiers};
use std::sync::{Arc, Mutex};
use std::time::Instant;

// Double-escape handler for clearing input
struct DoubleEscapeHandler {
    last_escape: Arc<Mutex<Option<Instant>>>,
}

impl DoubleEscapeHandler {
    fn new(last_escape: Arc<Mutex<Option<Instant>>>) -> Self {
        Self { last_escape }
    }
}

impl rustyline::ConditionalEventHandler for DoubleEscapeHandler {
    fn handle(&self, _evt: &rustyline::Event, _n: rustyline::RepeatCount, _positive: bool, _ctx: &EventContext) -> Option<Cmd> {
        let mut last_time = self.last_escape.lock().unwrap();
        let now = Instant::now();
        
        // Check if last Escape was within 500ms
        let is_double_escape = if let Some(last) = *last_time {
            now.duration_since(last).as_millis() < 500
        } else {
            false
        };
        
        if is_double_escape {
            // Double escape - clear the line
            *last_time = None;
            Some(Cmd::Kill(rustyline::Movement::WholeLine))
        } else {
            // Single escape - just record the time
            *last_time = Some(now);
            None // Let default Escape behavior happen
        }
    }
}

// Custom completer for slash commands
#[derive(Default)]
struct CommandCompleter;

impl Completer for CommandCompleter {
    type Candidate = Pair;

    fn complete(
        &self,
        line: &str,
        pos: usize,
        _ctx: &Context<'_>,
    ) -> rustyline::Result<(usize, Vec<Pair>)> {
        let commands = vec![
            "/tokens",
            "/context",
            "/tools",
            "/preview",
            "/clear",
            "/save",
            "/help",
        ];

        let mut candidates = Vec::new();
        let line_lower = line[..pos].to_lowercase();

        if line_lower.starts_with('/') {
            for cmd in commands {
                if cmd.starts_with(&line_lower) {
                    candidates.push(Pair {
                        display: cmd.to_string(),
                        replacement: cmd.to_string(),
                    });
                }
            }
        }

        Ok((0, candidates))
    }
}

impl Hinter for CommandCompleter {
    type Hint = String;

    fn hint(&self, line: &str, pos: usize, _ctx: &Context<'_>) -> Option<String> {
        let commands = vec!["/tokens", "/context", "/tools", "/preview", "/clear", "/save", "/help"];
        let line_lower = line[..pos].to_lowercase();

        if line_lower.starts_with('/') {
            for cmd in commands {
                if cmd.starts_with(&line_lower) && cmd.len() > pos {
                    return Some(cmd[pos..].to_string());
                }
            }
        }
        None
    }
}

impl Highlighter for CommandCompleter {}
impl Validator for CommandCompleter {}
impl Helper for CommandCompleter {}

#[tokio::main]
async fn main() -> Result<()> {
    println!("{}", "🪽 Angel Agent".bright_magenta().bold());
    println!("{}", "Type 'exit' or 'quit' to end the conversation".bright_black());
    println!("{}\n", "Commands: /tokens, /tools, /preview, /save, /clear, /help".bright_black());
    println!("{}", "Tip: Press Escape twice to clear input".bright_black());
    println!();

    let mut agent = Agent::new().await?;
    let mut rl = Editor::new()?;
    rl.set_helper(Some(CommandCompleter::default()));
    
    // Track last Escape key press for double-escape detection
    let last_escape_time = Arc::new(Mutex::new(None::<Instant>));
    
    // Bind Escape key to custom handler for double-escape clearing
    rl.bind_sequence(
        KeyEvent(KeyCode::Esc, Modifiers::empty()),
        rustyline::EventHandler::Conditional(Box::new(DoubleEscapeHandler::new(last_escape_time.clone()))),
    );

    loop {
        // Read input with autocomplete
        let readline = rl.readline(&format!("{}", "You: ".bright_green().bold()));

        let input = match readline {
            Ok(line) => {
                rl.add_history_entry(&line)?;
                line.trim().to_string()
            }
            Err(ReadlineError::Interrupted) => {
                // Ctrl+C
                println!("{}", "Goodbye! 👋".bright_magenta());
                break;
            }
            Err(err) => {
                eprintln!("{} {}", "Error:".bright_red().bold(), err);
                break;
            }
        };

        // Check for empty input
        if input.is_empty() {
            continue;
        }

        // Handle special commands
        match input.as_str() {
            "exit" | "quit" => {
                println!("{}", "Goodbye! 👋".bright_magenta());
                break;
            }
            "/tokens" | "/context" => {
                if let Err(e) = agent.show_context_info() {
                    eprintln!("{} {}", "Error:".bright_red().bold(), e);
                }
                continue;
            }
            "/tools" => {
                agent.list_tools();
                continue;
            }
            "/preview" => {
                if let Err(e) = agent.preview_next_request() {
                    eprintln!("{} {}", "Error:".bright_red().bold(), e);
                }
                continue;
            }
            "/clear" => {
                if let Err(e) = agent.clear_context() {
                    eprintln!("{} {}", "Error:".bright_red().bold(), e);
                }
                continue;
            }
            "/save" => {
                if let Err(e) = agent.save_context() {
                    eprintln!("{} {}", "Error:".bright_red().bold(), e);
                }
                continue;
            }
            "/help" => {
                println!("\n{}", "Available Commands:".bright_cyan().bold());
                println!("  {} - Show current context and token count", "/tokens".bright_yellow());
                println!("  {} - List all available tools (built-in and MCP)", "/tools".bright_yellow());
                println!("  {} - Preview what will be sent to LLM on next request", "/preview".bright_yellow());
                println!("  {} - Save conversation to logs/conversation_<timestamp>.json", "/save".bright_yellow());
                println!("  {} - Clear conversation history (reset context)", "/clear".bright_yellow());
                println!("  {} - Show this help message", "/help".bright_yellow());
                println!("  {} - Exit the program", "exit/quit".bright_yellow());
                println!("\n{}", "Shortcuts:".bright_cyan().bold());
                println!("  {} - Autocomplete slash commands", "Tab".bright_yellow());
                println!("  {} - Previous/next command", "↑/↓".bright_yellow());
                println!("  {} - Clear current input (press twice within 0.5s)", "Esc Esc".bright_yellow());
                println!("  {} - Interrupt (cancel input)", "Ctrl+C".bright_yellow());
                println!("  {} - Exit", "Ctrl+D".bright_yellow());
                println!();
                continue;
            }
            _ => {}
        }

        // Send to agent and get response
        if let Err(e) = agent.chat(&input).await {
            eprintln!("{} {}", "Error:".bright_red().bold(), e);
        }

        println!(); // Extra newline for readability
    }

    Ok(())
}
