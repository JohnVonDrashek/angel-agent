# ADR 001: Tool Output Truncation Strategy

**Status:** Accepted

**Date:** 2026-01-21

**Decision Makers:** Development Team

---

## Context

LLM agents frequently invoke tools (both built-in and MCP) that can return large amounts of data. For example, the `directory_tree` MCP tool returned 1.3MB of data when scanning a Rust project including build artifacts in the `/target` directory. This causes several problems:

1. **High token costs** - Large outputs consume significant context window space
2. **Degraded performance** - Models can get overwhelmed with irrelevant data
3. **Large logs** - Conversation logs become unwieldy (1.4MB for a single session)
4. **Wasted resources** - Sending massive outputs that the agent doesn't need

Environment/tool observations make up approximately **84% of an average agent context turn**, making them a prime target for optimization.

## Decision

We will implement **simple truncation (observation masking)** at a threshold of **10KB (10,000 bytes)** for all tool outputs, using a "head + tail" approach:

- Keep first 4KB of output
- Keep last 4KB of output
- Insert truncation marker in the middle: `\n\n[... Output truncated: removed X KB. Total size: Y KB. Consider using more specific parameters or requesting data in smaller chunks ...]\n\n`

This applies to:
- All MCP tool outputs
- All built-in tool outputs
- Both in-conversation and in saved logs

## Rationale

### Research Evidence

A systematic study titled **"The Complexity Trap: Simple Observation Masking Is as Efficient as LLM Summarization for Agent Context Management"** (JetBrains Research, NeurIPS 2025) directly compared simple truncation against LLM-based summarization:

**Key findings:**
- Both methods reduce costs by ~50% without degrading task performance
- Simple truncation **matched or exceeded** LLM summarization in accuracy
- Summarization caused **"Trajectory Elongation"** - it smoothed over failures, making agents not realize they were stuck
- Truncation is simpler, cheaper, and has **no hallucination risk**

**Citation:** Lindenbauer, T., et al. (2025). "The Complexity Trap: Simple Observation Masking Is as Efficient as LLM Summarization for Agent Context Management." NeurIPS 2025 Workshop on Deep Learning for Code.
**Link:** https://arxiv.org/html/2508.21433

### Industry Precedent

**10KB threshold** is the industry standard:
- **OpenAI Codex:** 10KB or 256 lines (https://github.com/openai/codex/issues/6426)
- **GPT-5.2:** 10KB fixed bytes truncation (https://github.com/openai/codex/issues/7906)
- **NVIDIA NeMo:** 2KB for general use (https://github.com/NVIDIA/NeMo-Agent-Toolkit/issues/748)

We chose 10KB as it provides a good balance between preserving useful information and preventing context bloat.

### Head + Tail Approach

Preserving both the beginning and end of output is superior to simple end-truncation because:
- Beginning often contains setup/initialization info
- End often contains final results/errors
- The marker clearly indicates missing content
- Agent can request more specific data if needed

## Alternatives Considered

### 1. LLM-Based Summarization
**Pros:**
- Preserves semantic meaning
- Potentially more intelligent compression

**Cons:**
- Requires extra LLM call (cost + latency)
- Can introduce hallucinations
- "Trajectory Elongation" problem - smooths over failures
- Research shows no performance benefit over simple truncation

**Decision:** Rejected - not worth the complexity

### 2. No Truncation
**Pros:**
- No information loss
- Simpler implementation

**Cons:**
- High token costs
- Context window exhaustion
- Poor agent performance on large outputs
- Large log files

**Decision:** Rejected - unsustainable

### 3. Smart Compression (e.g., LLMLingua2)
**Pros:**
- Token-aware compression
- Preserves structure

**Cons:**
- Complex implementation
- Research shows it underperforms simple truncation
- Can disrupt natural flow of text

**Decision:** Rejected - unnecessary complexity

### 4. Pagination/Streaming
**Pros:**
- No data loss
- Agent can request more data

**Cons:**
- Requires tool-specific implementations
- Not applicable to all tools
- Increases interaction complexity

**Decision:** Deferred - may add for specific tools later, but truncation handles general case

## Consequences

### Positive
- ✅ Reduced token costs (expected ~50% reduction in tool observation tokens)
- ✅ Smaller log files
- ✅ Better agent performance (less noise in context)
- ✅ Simple, maintainable implementation
- ✅ No hallucination risk
- ✅ Agents learn to be more specific with tool parameters

### Negative
- ⚠️ Information loss for outputs >10KB
- ⚠️ Agent may need to make multiple tool calls for large datasets
- ⚠️ Middle sections of output are lost (mitigated by head+tail approach)

### Neutral
- Agents can request more specific data if truncation removes needed info
- Users can still access full output via tool execution logs if needed

## Implementation

Location: `src/agent.rs` - tool execution handler

```rust
fn truncate_tool_output(output: &str, max_bytes: usize) -> String {
    if output.len() <= max_bytes {
        return output.to_string();
    }

    let head_size = max_bytes / 2;
    let tail_size = max_bytes / 2;
    let removed_bytes = output.len() - max_bytes;

    let head = &output[..head_size];
    let tail = &output[output.len() - tail_size..];

    format!(
        "{}\n\n[... Output truncated: removed {} KB. Total size: {} KB. Consider using more specific parameters or requesting data in smaller chunks ...]\n\n{}",
        head,
        removed_bytes / 1024,
        output.len() / 1024,
        tail
    )
}
```

Constant: `MAX_TOOL_OUTPUT_BYTES = 10_000`

## References

1. Lindenbauer, T., Slinko, I., Prokhorov, V., & Brockschmidt, M. (2025). "The Complexity Trap: Simple Observation Masking Is as Efficient as LLM Summarization for Agent Context Management." *NeurIPS 2025 Workshop on Deep Learning for Code*. https://arxiv.org/html/2508.21433

2. JetBrains Research. (2025). "Cutting Through the Noise: Smarter Context Management for LLM-Powered Agents." https://blog.jetbrains.com/research/2025/12/efficient-context-management/

3. OpenAI Codex. "Replace line-based tool output truncation with token-based limits." GitHub Issue #6426. https://github.com/openai/codex/issues/6426

4. OpenAI Codex. "GPT-5.2: hard 10KB tool-output truncation breaks full file reads and MCP results." GitHub Issue #7906. https://github.com/openai/codex/issues/7906

5. NVIDIA NeMo Agent Toolkit. "Large Tool Context Management with Truncation and Storage." GitHub Issue #748. https://github.com/NVIDIA/NeMo-Agent-Toolkit/issues/748

## Review Schedule

This decision should be reviewed if:
- Agent performance degrades due to truncation
- New research suggests better alternatives
- User feedback indicates truncation is too aggressive or not aggressive enough
- MCP tools evolve to support built-in pagination
