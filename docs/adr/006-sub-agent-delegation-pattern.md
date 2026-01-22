# ADR 006: Sub-Agent Delegation Pattern

**Status:** Accepted

**Date:** 2026-01-21

**Decision Makers:** Development Team

---

## Context

AI agents benefit from focused attention on complex tasks. When working on large codebases or multi-step changes, a single agent's context can become cluttered with conversation history, making it harder to maintain focus. Additionally, agents may need to delegate specialized work while continuing their primary task.

The challenge: how can an agent delegate complex tasks to a fresh instance without losing access to tools and capabilities?

## Decision

We will implement a **sub-agent delegation pattern** using the `spawn_subagent` tool. This allows the main agent to delegate tasks to a fresh agent instance with its own conversation context while inheriting all available MCP tools.

**Implementation:**
```rust
// New tool in src/agent.rs register_tools()
ChatCompletionTool {
    r#type: ChatCompletionToolType::Function,
    function: FunctionObjectArgs::default()
        .name("spawn_subagent")
        .description("Delegate a complex task to a fresh sub-agent...")
        .parameters(json!({
            "type": "object",
            "properties": {
                "task_description": {
                    "type": "string",
                    "description": "Clear, detailed description of what the sub-agent should accomplish"
                },
                "context": {
                    "type": "string",
                    "description": "Optional additional context"
                }
            },
            "required": ["task_description"]
        }))
}

// Handler in src/tools.rs
async fn spawn_subagent(args: &Value) -> Result<String> {
    // Create new Agent instance (loads all MCP tools)
    let mut subagent = Agent::new().await?;

    // Execute task with fresh context
    Box::pin(subagent.chat(&task_message)).await?;

    Ok("Sub-agent completed the task...")
}
```

## Rationale

### 1. Fresh Context for Complex Tasks

**Problem:** Main agent's context accumulates:
- Previous unrelated conversations
- Tool call histories
- Failed attempts and corrections

**Solution:** Sub-agent starts with clean slate:
- System message only
- No prior conversation baggage
- Full token budget for the task

### 2. Tool Inheritance

**Problem:** Sub-agent needs same capabilities as parent (filesystem, search, code analysis, etc.)

**Solution:** Agent::new() automatically:
- Loads all MCP servers from mcp.json
- Registers all MCP tools
- Registers built-in tools (execute_shell_command, spawn_subagent)

Sub-agent has **identical tool set** to parent:
```
🔌 Loading MCP tools...
✓ 28 MCP tools loaded
```

### 3. Async Recursion with Boxing

**Problem:** Rust detects recursive async functions:
```
Agent::chat() → execute_tool() → spawn_subagent() → Agent::chat()
```

**Solution:** Use `Box::pin` for async recursion:
```rust
Box::pin(subagent.chat(&task_message)).await?;
```

This allocates the future on the heap, breaking the infinite size requirement.

### 4. Orchestrator Pattern

**Philosophy:** Main agent acts as orchestrator:
- Evaluates task complexity
- Decides when to delegate
- Spawns sub-agents for focused work
- Continues own work in parallel (theoretically)

Sub-agent acts as specialist:
- Receives clear task description
- Has fresh context for focus
- Uses all available tools
- Returns results when complete

## Use Cases

**When to use spawn_subagent:**

1. **Multi-file refactoring**
   - Task: "Refactor authentication system to use JWT instead of sessions"
   - Sub-agent explores codebase, plans changes, executes refactor

2. **Feature implementation**
   - Task: "Add dark mode support to the CLI with user preferences"
   - Sub-agent implements feature end-to-end with fresh context

3. **Complex debugging**
   - Task: "Investigate and fix the memory leak in the MCP connection pool"
   - Sub-agent traces issue systematically without distraction

4. **Documentation generation**
   - Task: "Generate comprehensive API documentation for all public modules"
   - Sub-agent analyzes code and creates docs

**When NOT to use spawn_subagent:**

- Simple single-tool operations (e.g., "list files")
- Quick edits (e.g., "fix typo in README")
- Tasks requiring parent's conversation history

## Consequences

### Positive

- ✅ **Fresh context** - Sub-agent starts clean, no conversation baggage
- ✅ **Tool inheritance** - Full access to MCP ecosystem (filesystem, search, etc.)
- ✅ **Focused execution** - Sub-agent dedicated to single task
- ✅ **Scalable pattern** - Sub-agents can spawn their own sub-agents (if needed)
- ✅ **Async-compatible** - Properly handles async recursion with boxing
- ✅ **Simple implementation** - Reuses existing Agent::new() and chat() logic

### Negative

- ⚠️ **Double API costs** - Both agents use OpenAI API tokens
- ⚠️ **Sequential execution** - Sub-agent blocks parent until completion
- ⚠️ **No context sharing** - Sub-agent doesn't see parent's conversation history
- ⚠️ **Output interleaving** - Sub-agent output mixed with parent's stdout
- ⚠️ **No progress streaming** - Parent waits without visibility into sub-agent progress

### Trade-offs

**Context Isolation vs Sharing:**
- **Choice:** Complete isolation - sub-agent gets task_description only
- **Benefit:** Cleaner context, forced explicit communication
- **Cost:** Must pass relevant context manually

**Synchronous vs Async:**
- **Choice:** Synchronous execution (parent waits for sub-agent)
- **Benefit:** Simpler implementation, guaranteed completion
- **Cost:** Parent blocked during sub-agent work

**Tool Duplication:**
- **Choice:** Full tool inheritance (28 tools loaded for each sub-agent)
- **Benefit:** Sub-agent has complete capabilities
- **Cost:** Negligible overhead (tool definitions are small)

## Future Enhancements

1. **Async Sub-Agents**
   - Spawn sub-agents in background tasks
   - Parent continues work while sub-agent runs
   - Poll for completion or receive notifications

2. **Bidirectional Communication**
   - Sub-agent can ask parent for clarification
   - Parent can provide additional context mid-execution
   - Implement "ask_parent" tool for sub-agents

3. **Sub-Agent Pools**
   - Spawn multiple sub-agents for parallel work
   - Coordinate distributed tasks (e.g., "refactor each module in parallel")
   - Aggregate results from multiple sub-agents

4. **Context Snapshot Passing**
   - Optionally pass subset of parent's context to sub-agent
   - Selective history sharing (e.g., last 5 messages only)
   - Balance between isolation and context availability

5. **Progress Streaming**
   - Stream sub-agent output back to parent
   - Display progress without blocking
   - Allow parent to monitor or intervene

## Implementation Details

### File Changes

**src/agent.rs:**
- Added `spawn_subagent` tool definition in `register_tools()`
- Tool accepts: `task_description` (required), `context` (optional)
- Tool description guides agent on when to use it

**src/tools.rs:**
- Added `use crate::agent::Agent;` import
- Added `spawn_subagent` case to `execute_tool()` match
- Implemented `async fn spawn_subagent(args: &Value) -> Result<String>`
- Uses `Box::pin` for async recursion
- Prints visual separators to distinguish sub-agent output

### Recursion Handling

**Compiler Error:**
```
error[E0733]: recursion in an async fn requires boxing
```

**Solution:**
```rust
// Before (causes error)
subagent.chat(&task_message).await?;

// After (compiles)
Box::pin(subagent.chat(&task_message)).await?;
```

The `Box::pin` allocates the future on the heap, satisfying Rust's requirement for sized types in recursive async contexts.

## Testing

**Manual Test:**
```bash
echo "Use the spawn_subagent tool to create a simple README.md file for a test project" | cargo run --release
```

**Expected behavior:**
1. Main agent recognizes complex task
2. Main agent calls `spawn_subagent` tool
3. Sub-agent spawns with fresh context
4. Sub-agent loads all 28 MCP tools
5. Sub-agent generates README content
6. Sub-agent completes and returns
7. Main agent receives completion signal

**Test result:** ✅ Success - sub-agent executed task autonomously with full tool access

## Review Schedule

This decision should be reviewed if:
- Sub-agent costs become prohibitive (evaluate async delegation)
- Need for bidirectional communication emerges
- Context isolation causes friction (evaluate selective sharing)
- Performance issues from sequential execution
- Rust async recursion limits become problematic

## References

### Design Patterns

1. **Orchestrator Pattern:** Main agent delegates specialized tasks to sub-agents
2. **Fresh Context Pattern:** Each sub-agent starts with clean conversation history
3. **Tool Inheritance Pattern:** Sub-agents inherit parent's tool ecosystem

### Technical References

1. **Rust Async Recursion:** https://rust-lang.github.io/async-book/07_workarounds/04_recursion.html
2. **Box::pin Documentation:** https://doc.rust-lang.org/std/boxed/struct.Box.html#method.pin
3. **Agent Architecture:** src/agent.rs, src/tools.rs
