# ADR 003: System Prompt Design - General Principles Over Specific Rules

**Status:** Accepted

**Date:** 2026-01-21

**Decision Makers:** Development Team

---

## Context

Initial system prompts were overfitted to specific tasks, containing detailed instructions like:
- "For project exploration: Use pack_codebase tool with the current directory path"
- "Use execute_shell_command to get information you need (pwd, ls, etc.)"
- "When exploring codebases, focus on source files and exclude build artifacts..."

This caused two problems:
1. **Overfitting** - Prompts were optimized for one specific question ("Tell me about this project") but not general-purpose
2. **Brittleness** - Adding more task-specific rules would lead to bloated, contradictory prompts

Additionally, the agent was asking users for information it could obtain itself (e.g., asking for directory path instead of using available tools).

## Decision

We will implement a **minimal, general-purpose system prompt** with three layers:

### Layer 1: Environment Context (Dynamic)
Provide execution state the agent needs to operate:
```
ENVIRONMENT CONTEXT:
- Current working directory: <path>
- OS: <os>
```

### Layer 2: General Principles (Static)
High-level behavioral guidance that applies to all tasks:
```
PRINCIPLES:
- Be proactive: use available tools to gather information instead of asking the user
- Choose the most appropriate tool for each task based on tool descriptions
- Be concise but thorough
```

### Layer 3: Tool Descriptions (Enhanced)
Task-specific guidance embedded in individual tool descriptions (see ADR 002):
- `pack_codebase`: "PREFERRED TOOL for project exploration..."
- `file_system_read_directory`: "For specific directory operations only. For project exploration, prefer pack_codebase..."

## Rationale

### Research Evidence

**Principles vs Rules:**
- Research comparing "principles" (high-level values) vs "rules" (explicit instructions) found **no meaningful differences** in effectiveness
- What matters is avoiding overfitting to specific tasks
- **Citation:** "Can We Prompt Our Way to Safety? Comparing System Prompts" (LessWrong, 2025)

**The "Right Altitude" Approach:**
- Anthropic recommends system prompts at the **"Goldilocks zone"** between:
  - Too specific: "engineers hardcoding complex, brittle logic in their prompts"
  - Too general: overly vague instructions that don't guide behavior
- Guidance: "Strive for the minimal set of information that fully outlines your expected behavior"
- **Citation:** Anthropic, "Effective Context Engineering for AI Agents" (2024)

**Environment Context is Critical:**
- Research shows providing **detailed environmental context (OS, directory structure)** is crucial for agent operation
- Agents should understand their execution environment without asking users
- **Citation:** UserJot, "Best Practices for Building Agentic AI Systems" (2025)

**Proactive vs Reactive Agents:**
- Most LLM agents work in a **reactive paradigm**, requiring explicit user instructions
- Proactive agents should: (1) search for unspecified issues, (2) identify bottlenecks, (3) execute resolutions **without asking user**
- Fine-tuned proactive agents achieved 66.47% F1-Score in offering assistance without prompts
- **Citation:** "Proactive Agent: Shifting LLM Agents from Reactive Responses to Active Assistance" (arXiv:2410.12361v3, 2025)

**Minimal Effective Prompts:**
- Goal: "Discover the minimal set of prompts that consistently produce high-quality, reliable agent behaviors"
- Principle: "Keep context informative, yet tight"
- Production examples (Bolt, Cursor) use shorter prompts with general principles
- **Citation:** PromptHub, "Prompt Engineering for AI Agents" (2024)

**Tool-Specific Guidance:**
- Place task-specific instructions in **tool descriptions**, not system prompt
- System prompt defines role and principles; tools define their own use cases
- This separates concerns and prevents prompt bloat
- **Citation:** Anthropic, "Writing Tools for Agents" (2024)

## Alternatives Considered

### 1. Detailed Task-Specific Rules
**Approach:** Enumerate specific scenarios and instructions
```
- For project exploration: Use pack_codebase tool
- For file reading: Use read_file tool
- For directory listing: Use file_system_read_directory
- When exploring codebases, exclude .git, target/, node_modules/...
```

**Pros:**
- Explicit guidance for known scenarios
- No ambiguity for covered cases

**Cons:**
- Overfits to specific tasks
- Prompt bloat as more tasks are added
- Cannot cover all possible scenarios
- Research shows no benefit over general principles

**Decision:** Rejected - violates "minimal effective" principle

### 2. No System Prompt / Minimal Role Only
**Approach:** Rely entirely on tool descriptions and model capabilities
```
You are a helpful AI assistant.
```

**Pros:**
- Maximum flexibility
- No overfitting risk
- Minimal tokens

**Cons:**
- No environmental context (agent doesn't know working directory)
- No behavioral guidance (agent asks user for obtainable information)
- Research shows environment context is critical

**Decision:** Rejected - insufficient guidance

### 3. Few-Shot Examples in System Prompt
**Approach:** Include examples of good agent behavior
```
Example 1: When asked about a project, first use pwd to get the path...
Example 2: When listing files, use pack_codebase for comprehensive analysis...
```

**Pros:**
- Clear demonstrations
- Teaching through example

**Cons:**
- High token cost (~500 tokens per example)
- Examples are task-specific (overfitting)
- Not cacheable unless >1024 tokens total
- Violates "minimal effective" principle

**Decision:** Rejected - too verbose, overfitting

### 4. Hybrid: General Principles + Key Examples
**Approach:** Mix general principles with 1-2 canonical examples

**Pros:**
- Balance between guidance and flexibility
- Examples illustrate principles

**Cons:**
- Still adds ~200-500 tokens
- Examples may bias toward specific patterns
- Research shows principles alone are sufficient

**Decision:** Deferred - may revisit if principles prove insufficient

## Consequences

### Positive
- ✅ **General-purpose** - Works for any task, not just project exploration
- ✅ **Minimal tokens** - ~60 tokens for system prompt (cacheable)
- ✅ **Proactive behavior** - Agent uses tools instead of asking user
- ✅ **Environment aware** - Knows working directory and OS
- ✅ **Maintainable** - Adding new tools doesn't require system prompt changes
- ✅ **Research-backed** - Follows industry best practices from Anthropic, ProactiveBench, etc.
- ✅ **Separation of concerns** - System prompt for role/principles, tools for specifics

### Negative
- ⚠️ **Less explicit** - Agent must infer correct tool from descriptions
- ⚠️ **Relies on tool descriptions** - Quality of tool descriptions becomes critical
- ⚠️ **May need refinement** - Principles may need adjustment based on observed behavior

### Neutral
- Environment context (working directory) dynamically updated at startup and context reset
- Tool descriptions (ADR 002) handle task-specific guidance
- Can add more principles if patterns emerge, but start minimal

## Implementation

**Location:** `src/agent.rs:96-115`, `src/agent.rs:407-425`

```rust
// Get current working directory for environment context
let cwd = std::env::current_dir()
    .map(|p| p.display().to_string())
    .unwrap_or_else(|_| "unknown".to_string());

// System message with environment context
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
```

**Token Cost:** ~60 tokens (cacheable via OpenAI prompt caching)

## Expected Impact

- **Reduced user friction** - Agent doesn't ask for information it can obtain
- **Better tool selection** - Agent reads tool descriptions to choose appropriate tools
- **Maintainability** - New tools work without system prompt changes
- **Token efficiency** - Minimal prompt size, cached after first request

## References

1. LessWrong. (2025). "Can We Prompt Our Way to Safety? Comparing System Prompts (Principles vs Rules)." https://www.lesswrong.com/posts/hgMDvLyomQjpKiG2v/cs-2881r-can-we-prompt-our-way-to-safety-comparing-system

2. Anthropic. (2024). "Effective Context Engineering for AI Agents." https://www.anthropic.com/engineering/effective-context-engineering-for-ai-agents

3. Anthropic. (2024). "Writing Tools for Agents." https://www.anthropic.com/engineering/writing-tools-for-agents

4. UserJot. (2025). "Best Practices for Building Agentic AI Systems." https://userjot.com/blog/best-practices-building-agentic-ai-systems

5. arXiv:2410.12361v3. (2025). "Proactive Agent: Shifting LLM Agents from Reactive Responses to Active Assistance." https://arxiv.org/html/2410.12361v3

6. arXiv:2510.19771v1. (2025). "Beyond Reactivity: Measuring Proactive Problem Solving in LLM Agents (PROBE Benchmark)." https://arxiv.org/html/2510.19771v1

7. PromptHub. (2024). "Prompt Engineering for AI Agents." https://www.prompthub.us/blog/prompt-engineering-for-ai-agents

8. The Agent Architect. (2024). "4 Essential Tips for Writing System Prompts That Make Your AI Agents Actually Work." https://theagentarchitect.substack.com/p/4-tips-writing-system-prompts-ai-agents-work

9. Managing AI Agent State. (2024). "Controlling Agent State with Prompt Design." https://apxml.com/courses/prompt-engineering-agentic-workflows/chapter-2-advanced-prompting-agent-control/controlling-agent-state-prompt-design

## Review Schedule

This decision should be reviewed if:
- Agent consistently makes poor tool choices despite clear tool descriptions
- Users report agent asking for information it should obtain itself
- New research suggests different system prompt strategies
- Prompt caching behavior changes significantly
- Agent behavior degrades across diverse tasks
