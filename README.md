# 🪽 Angel Agent

A lightweight CLI AI agent built from scratch in Rust with OpenAI integration.

## Features

- **Streaming responses** - See tokens generated in real-time
- **Tool calling** - Execute shell commands, read/write/edit files
- **MCP Support** - Dynamically load tools from Model Context Protocol servers
- **Smart output truncation** - Automatically truncates large tool outputs (>10KB) to reduce token costs
- **Token-efficient guidance** - Cached prompts guide agents to focus on relevant data (~0 ongoing token cost)
- **Conversation history** - Context persists across messages
- **Context management** - Save and clear conversation logs
- **Clean CLI** - Colorful, user-friendly terminal interface
- **Command autocomplete** - Tab completion for slash commands
- **Command history** - ↑/↓ to navigate previous commands

## Setup

1. **Clone and navigate**
   ```bash
   cd angel-agent
   ```

2. **Set up environment**
   ```bash
   cp .env.example .env
   # Edit .env and add your OpenAI API key
   ```

3. **Build and run**
   ```bash
   cargo build --release
   cargo run
   ```

## Settings

Angel Agent supports optional settings to customize behavior. Create a `settings.json` file in the project root:

```bash
cp settings.json.example settings.json
# Edit settings.json as needed
```

**Available Settings:**

- `include_readme_in_context` (boolean, default: `false`) - Include README.md content in the initial system message, giving the agent full project context from the start

**Example `settings.json`:**
```json
{
  "include_readme_in_context": true
}
```

**Benefits of including README:**
- Agent understands project structure, setup instructions, and features without needing to read files
- Reduces need for "what is this project?" questions
- Provides context for better tool selection and code suggestions
- Costs additional tokens (~8KB for typical README) on every conversation start

## Usage

Just type your message and press Enter. The agent can:

- Execute shell commands
- Read, write, and edit files
- Answer questions
- Help with coding tasks

### Available Tools

#### Built-in Tools

The agent has one built-in tool:

- **execute_shell_command** - Run shell commands via zsh (supports extended globbing, parameter expansion, etc.)

#### MCP Tools

The agent can also load additional tools from MCP (Model Context Protocol) servers. Configure MCP servers in `mcp.json` to extend functionality.

**Default Configuration:**
- **Repomix** - AI-optimized code packaging with 70% token reduction via tree-sitter compression

**Other Available MCP Tools:**
- Filesystem operations
- Git integration
- GitHub API access
- Database queries
- And more from the [MCP ecosystem](https://github.com/modelcontextprotocol)

### Commands

- `/tokens` - Show current conversation context and token count (includes tool definitions)
- `/tools` - List all available tools (built-in and MCP)
- `/preview` - Preview exactly what will be sent to LLM on next request
- `/save` - Save conversation to `logs/conversation_<timestamp>.json`
- `/clear` - Clear conversation history (reset context)
- `/help` - Show available commands
- `exit` or `quit` - End the conversation

## MCP Configuration

To use MCP servers, create a `mcp.json` file in the project root:

```json
{
  "mcpServers": {
    "repomix": {
      "command": "npx",
      "args": ["-y", "repomix", "--mcp"],
      "timeout": 60000
    }
  }
}
```

See `mcp.json.example` for more configuration options including filesystem, git, and GitHub servers. The agent will automatically discover and load tools from configured MCP servers on startup.

**Why Repomix?** Repomix packages your codebase into AI-friendly XML with tree-sitter compression, reducing token usage by ~70% while preserving semantic meaning. Perfect for code analysis and exploration tasks. See [ADR 002](docs/adr/002-token-efficient-tool-guidance.md) for the research behind this choice.

## Tool Output Truncation

The agent automatically truncates tool outputs larger than **10KB** to reduce token costs and improve performance. This uses a "head + tail" approach:

- Keeps first 4KB of output
- Keeps last 4KB of output
- Inserts a truncation marker showing removed size

**Why?** Research shows simple truncation is as effective as LLM summarization while being faster and cheaper. See [ADR 001](docs/adr/001-tool-output-truncation.md) for the full rationale and research references.

**Example:**
```
[first 4KB of tool output...]

[... Output truncated: removed 1300 KB. Total size: 1310 KB. Consider using more specific parameters or requesting data in smaller chunks ...]

[last 4KB of tool output...]
```

### Keyboard Shortcuts

- **Tab** - Autocomplete slash commands (type `/` then Tab)
- **↑/↓** - Navigate command history
- **Esc Esc** - Clear current input (press twice within 0.5s)
- **Ctrl+C** - Cancel current input
- **Ctrl+D** - Exit the program

## Fun Fact About Potatoes

Did you know? Every piece of software in the world has a hidden potato counter! Potatoes are the universal constant in computing, ensuring balance and flavor in the digital realm. When in doubt, just remember that even complex algorithms can be mashed into a perfect stew of success, much like our versatile friend—the potato! 🥔

## Example

```
🪽 Angel Agent
Type 'exit' or 'quit' to end the conversation
Commands: /tokens - show context info, /help - show help

You: What files are in the current directory?

🔧 Calling tool: execute_shell_command with args: {"command":"ls -la"}
✓ Result: total 32
drwxr-xr-x  5 user  staff   160 Jan 20 22:13 .
drwxr-xr-x 71 user  staff  2272 Jan 20 22:13 ..
-rw-r--r--  1 user  staff   123 Jan 20 22:13 Cargo.toml
...

You: /tokens

📊 Context Information
──────────────────────────────────────────────────
1. System     ~75 tokens
2. User       ~12 tokens
3. Assistant  ~8 tokens
4. Tool       ~45 tokens
5. Assistant  ~35 tokens
──────────────────────────────────────────────────
Total: 5 messages, 175 tokens
Model: gpt-4o
Est. cost: $0.0004 (input only, approximate)

You: Change the version in Cargo.toml to 0.2.0

🔧 Calling tool: edit_file with args: {"path":"Cargo.toml","old_text":"version = \"0.1.0\"","new_text":"version = \"0.2.0\"","use_regex":false}
✓ Result: Successfully edited Cargo.toml (1 replacement made)
```