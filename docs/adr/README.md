# Architecture Decision Records (ADRs)

This directory contains Architecture Decision Records (ADRs) for Angel Agent.

## What is an ADR?

An ADR is a document that captures an important architectural decision made along with its context and consequences. ADRs help teams understand:
- Why certain decisions were made
- What alternatives were considered
- What tradeoffs were accepted

## Format

Each ADR follows this structure:
- **Status** - Proposed, Accepted, Deprecated, Superseded
- **Context** - What is the issue we're facing?
- **Decision** - What we decided to do
- **Rationale** - Why did we choose this?
- **Alternatives Considered** - What other options did we evaluate?
- **Consequences** - What are the positive/negative outcomes?
- **References** - Research papers, articles, discussions

## Index

| ADR | Title | Status | Date |
|-----|-------|--------|------|
| [001](001-tool-output-truncation.md) | Tool Output Truncation Strategy | Accepted | 2026-01-21 |
| [002](002-token-efficient-tool-guidance.md) | Token-Efficient Tool Guidance Strategy | Accepted | 2026-01-21 |
| [003](003-system-prompt-design.md) | System Prompt Design - General Principles Over Specific Rules | Accepted | 2026-01-21 |
| [004](004-web-search-api-selection.md) | Web Search API Selection Based on Academic Research | Accepted | 2026-01-21 |
| [005](005-filesystem-mcp-selection.md) | Filesystem MCP Selection | Accepted | 2026-01-21 |
| [006](006-sub-agent-delegation-pattern.md) | Sub-Agent Delegation Pattern | Accepted | 2026-01-21 |
| [007](007-api-retry-exponential-backoff.md) | API Retry with Exponential Backoff | Accepted | 2026-01-21 |

## Guidelines

- ADRs are numbered sequentially (001, 002, 003, etc.)
- ADRs are immutable once accepted - create a new ADR to supersede old ones
- Include research/sources when making technical decisions
- Keep ADRs concise but comprehensive
