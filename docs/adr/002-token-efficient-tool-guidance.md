# ADR 002: Token-Efficient Tool Guidance Strategy

**Status:** Accepted

**Date:** 2026-01-21

**Decision Makers:** Development Team

---

## Context

After implementing tool output truncation (ADR 001), we observed that agents were still making inefficient tool calls. For example, when asked "Tell me about this project," the agent would call `directory_tree` on the entire codebase including build artifacts (`/target`, `.git`, `node_modules/`), resulting in:

1. **1.3MB of unnecessary data** scanned by MCP server (wasted computation)
2. **Low-quality truncated data** - the 10KB sent to the model was mostly build artifacts
3. **Suboptimal responses** - agent synthesized answers from irrelevant file paths

The root issue: **agents don't inherently understand software project conventions** like excluding build directories.

## Decision

We will implement **minimal, cached guidance** using a 3-tier token-efficient approach:

### Tier 1: MCP Tool Description Enhancement
When loading MCP tools, detect directory-related tools (`directory`, `tree`, `list` in name) and append guidance:
```
"Focus on source files; exclude build artifacts (.git, target/, node_modules/, dist/, build/)"
```

### Tier 2: System Prompt Enhancement
Add one sentence to the system message:
```
"When exploring codebases, focus on source files and exclude build artifacts (.git, target/, node_modules/, dist/, build/)."
```

### Tier 3: (Future) Parameter Defaults
If needed, add a proxy layer to inject `exclude_patterns` into tool parameters structurally (zero token cost).

**Total token cost: ~40 tokens, cached after first request = effectively 0 ongoing cost**

## Rationale

### Research Evidence

**Minimum Viable Tokens Principle:**
- Research showed one case reduced prompts from 3,000 → 890 tokens (70% cut) while **improving** eval pass rate 82% → 96%
- Anthropic research: "Good context engineering means finding the smallest possible set of high-signal tokens that maximize likelihood of desired outcome"

**Prompt Caching Optimization:**
- OpenAI prompt caching (Oct 2024) provides 50-90% cost reduction on cached tokens (75% for GPT-4.1)
- Tool calling benefits specifically: "extensive tool definitions placed at the beginning ensure subsequent calls benefit from cached processing"
- Requires 1024+ tokens to cache, lasts 5-10 minutes (up to 1 hour off-peak)
- **Key strategy:** Static content (system prompt, tool defs) at top = free after first request

**Prompt Optimization > Scaling:**
- Multi-agent research (Sep 2025) proved "prompt optimization shows significant advantages in token-effectiveness over other building blocks like scaling with more agents"

**Poor Data Serialization:**
- MCP research found tools waste 40-70% of tokens through unnecessary formatting overhead
- Bloated prompts increase latency, cost, and hallucination risk

## Alternatives Considered

### 1. Verbose Few-Shot Examples
**Approach:** Include 3-5 examples of good vs bad tool use

**Pros:**
- Clear demonstration of desired behavior
- Teaches through example

**Cons:**
- **~1,500-2,000 tokens per conversation** (500 tokens × 3-4 examples)
- Not cached unless >1024 tokens
- High ongoing cost
- Lower signal density

**Decision:** Rejected - violates Minimum Viable Tokens principle

### 2. Detailed Explanations
**Approach:** Explain why build artifacts should be excluded

**Pros:**
- Educational for the model
- Thorough context

**Cons:**
- **~300-500 additional tokens**
- Redundant - simple directive is sufficient
- Research shows shorter prompts often yield sharper responses

**Decision:** Rejected - unnecessary verbosity

### 3. No Guidance (Rely on Model Knowledge)
**Approach:** Assume models understand software conventions

**Pros:**
- Zero token cost
- Simplest implementation

**Cons:**
- Models don't reliably know project-specific conventions
- Already proven to fail (1.3MB directory_tree example)
- Reactive rather than proactive

**Decision:** Rejected - proven insufficient

### 4. MCP Server Modification
**Approach:** Change MCP filesystem server to respect .gitignore

**Pros:**
- Structural solution (zero prompt tokens)
- Handles problem at source

**Cons:**
- Official `@modelcontextprotocol/server-filesystem` doesn't support this (GitHub issue #2219)
- Requires maintaining custom MCP server
- Not portable to other MCP servers

**Decision:** Deferred - may pursue later, but doesn't help with third-party MCP tools

## Consequences

### Positive
- ✅ **Minimal token cost** - 40 tokens total, cached after first request
- ✅ **Leverages prompt caching** - effectively free after warmup
- ✅ **High signal density** - direct, actionable guidance
- ✅ **Portable** - works with any MCP server
- ✅ **Simple implementation** - 3 lines of code changed
- ✅ **Research-backed** - follows industry best practices

### Negative
- ⚠️ **Not foolproof** - agents may still ignore guidance occasionally
- ⚠️ **Maintenance** - need to keep exclude list updated for new ecosystems
- ⚠️ **Language in descriptions** - MCP tool descriptions now show guidance text

### Neutral
- If guidance proves insufficient, can add Tier 3 (parameter defaults) without changing architecture
- Cached guidance means no cost to experiment with refinements

## Implementation

**Location:** `src/mcp.rs:115-119`, `src/agent.rs:98`, `src/agent.rs:388`

```rust
// Tier 1: MCP tool description enhancement (mcp.rs)
let base_description = tool.description.as_deref().unwrap_or("MCP tool");
let enhanced_description = if tool_name.contains("directory") || tool_name.contains("tree") || tool_name.contains("list") {
    format!("{}. Focus on source files; exclude build artifacts (.git, target/, node_modules/, dist/, build/)", base_description)
} else {
    base_description.to_string()
};

// Tier 2: System prompt enhancement (agent.rs)
.content("You are a helpful AI assistant. You can execute commands, read files, and help with various tasks. Be concise but thorough. When exploring codebases, focus on source files and exclude build artifacts (.git, target/, node_modules/, dist/, build/).")
```

## Expected Impact

- **Token savings:** ~1,760 tokens per conversation vs verbose approach
- **Cost reduction:** After cache warmup, effectively 0 ongoing tokens for guidance
- **Data quality improvement:** Agents should request more focused, relevant data
- **Reduced MCP server computation:** Fewer unnecessary file scans

## References

1. Netanel Avraham. (2024). "Token Optimization Strategies for AI Agents." *Medium - Elementor Engineers*. https://medium.com/elementor-engineers/optimizing-token-usage-in-agent-based-assistants-ffd1822ece9c

2. Anthropic. (2024). "Effective Context Engineering for AI Agents." https://www.anthropic.com/engineering/effective-context-engineering-for-ai-agents

3. OpenAI. (2024). "Prompt Caching." *OpenAI API Documentation*. https://platform.openai.com/docs/guides/prompt-caching

4. Portkey. (2024). "OpenAI's Prompt Caching: A Deep Dive." https://portkey.ai/blog/openais-prompt-caching-a-deep-dive/

5. K2View. (2024). "MCP Strategies for Grounded Prompts and Token-Efficient LLM Context." https://www.k2view.com/blog/mcp-strategies-for-grounded-prompts-and-token-efficient-llm-context/

6. arXiv:2502.02533. (2025). "Multi-Agent Design: Optimizing Agents with Better Prompts and Topologies." https://arxiv.org/html/2502.02533v1

7. arXiv:2601.06007. (2025). "Don't Break the Cache: An Evaluation of Prompt Caching for Long-Horizon Agentic Tasks." https://arxiv.org/html/2601.06007v1

8. Chakrabarti, K. (2026). "4 Research Backed Prompt Optimization Techniques to Save Your Tokens." *Medium*. https://medium.com/@koyelac/4-research-backed-prompt-optimization-techniques-to-save-your-tokens-ede300ec90dc

## Update: MCP Server Selection (2026-01-21)

After testing, we discovered the official `@modelcontextprotocol/server-filesystem` doesn't support .gitignore or exclude patterns ([GitHub Issue #2219](https://github.com/modelcontextprotocol/servers/issues/2219)). Agents still scanned build artifacts despite system prompt guidance because the tool lacked capability to exclude directories.

**Decision:** Switch to **Repomix MCP Server**

**Rationale:**
- Tree-sitter compression reduces token usage by ~70%
- AI-optimized code packaging designed for LLM consumption
- Intelligently analyzes codebase structure
- Packages code into consolidated XML with metrics, file tree, formatted content
- Solves the root problem structurally rather than through prompt engineering

**Configuration:**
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

This aligns with our token-efficiency goals and provides better tool capability than workarounds.

**References:**
- [Repomix MCP Server Documentation](https://repomix.com/guide/mcp-server)
- [Repomix GitHub](https://github.com/yamadashy/repomix)

## Review Schedule

This decision should be reviewed if:
- Agents continue to make inefficient tool calls despite guidance
- New research suggests better token-efficient approaches
- Prompt caching behavior changes significantly
- User feedback indicates guidance is insufficient or too restrictive
- Repomix proves inadequate for filesystem operations
