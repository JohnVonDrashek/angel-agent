# ADR 005: Filesystem MCP Selection

**Status:** Accepted

**Date:** 2026-01-21

**Decision Makers:** Development Team

---

## Context

The agent needs file system access to read, write, and edit files for various tasks like code generation, documentation updates, and configuration management. Multiple filesystem MCP servers are available, but they vary in capabilities, security models, and maintenance status.

## Decision

We will use **@modelcontextprotocol/server-filesystem** - the official filesystem MCP server from the Model Context Protocol organization.

**Configuration:**
```json
{
  "mcpServers": {
    "filesystem": {
      "command": "npx",
      "args": ["-y", "@modelcontextprotocol/server-filesystem", "/Users/gfelter"],
      "timeout": 30000
    }
  }
}
```

## Rationale

### Official & Well-Maintained

**@modelcontextprotocol/server-filesystem** is:
- ✅ **Official** - Published by Model Context Protocol organization
- ✅ **Anthropic-maintained** - Maintained by Anthropic engineers (jspahrsummers, pcarleton, ashwin-ant, etc.)
- ✅ **Recently updated** - Published 2026-01-14 (active development)
- ✅ **Canonical implementation** - Reference implementation of filesystem MCP capabilities

### Comprehensive File Operations

**Read Operations:**
- Read file contents (text or binary/base64)
- List directory contents with metadata
- Search files using glob patterns
- Generate directory tree structures
- File metadata (size, timestamps, permissions)

**Write Operations:**
- Create new files or overwrite existing ones
- Edit files with advanced pattern matching
- Create directories (including parent directories)
- Move/rename files and directories

**Edit Capabilities:**
- Multi-line content matching
- Whitespace normalization with indentation preservation
- Git-style diff output
- Dry-run preview mode before applying changes

### Security Model

**Directory Access Control:**
- Requires explicit allowed directories via command-line arguments
- Supports MCP Roots for dynamic directory updates (if client supports)
- Prevents access outside allowed directories
- Clear security boundary for filesystem operations

## Alternatives Considered

### 1. Build Custom Filesystem Tools

**Approach:** Implement filesystem operations directly in Rust as native agent tools

**Pros:**
- Full control over implementation
- No external dependencies
- Potentially better performance

**Cons:**
- Reinventing the wheel
- Maintenance burden
- No benefit from MCP ecosystem improvements
- Would need to implement security model ourselves

**Decision:** Rejected - official MCP server provides everything needed

### 2. Other Filesystem MCP Servers

**Approach:** Use third-party filesystem MCP implementations

**Cons:**
- No official/canonical alternatives found
- Would lack Anthropic maintenance guarantee
- Official server is comprehensive enough

**Decision:** Rejected - official server is clearly the best choice

## Consequences

### Positive

- ✅ **Comprehensive capabilities** - All necessary file operations available
- ✅ **Official support** - Maintained by Anthropic/MCP organization
- ✅ **Security-focused** - Directory access control built-in
- ✅ **Active development** - Recently updated, will receive improvements
- ✅ **17 tools available** - Rich set of file operations
- ✅ **No API keys needed** - Local filesystem access

### Negative

- ⚠️ **Local filesystem only** - No remote filesystem support (not needed for our use case)
- ⚠️ **Directory restrictions** - Must specify allowed directories upfront
- ⚠️ **No delete operation** - Missing explicit delete tool (can work around with OS commands if needed)

### Neutral

- Requires Node.js/npx (already a dependency for other MCP servers)
- Directory access limited to `/Users/gfelter` (appropriate for single-user agent)

## Implementation

**Location:** `mcp.json`

**MCP Server:** `@modelcontextprotocol/server-filesystem` (npm package)

**Configuration:**
```json
{
  "mcpServers": {
    "filesystem": {
      "command": "npx",
      "args": ["-y", "@modelcontextprotocol/server-filesystem", "/Users/gfelter"],
      "timeout": 30000
    }
  }
}
```

**Allowed Directory:** `/Users/gfelter` (user home directory)

**Requirements:**
- Node.js 18 or higher
- npx (comes with Node.js)

## Expected Impact

- Agent can read, write, and edit files in user's home directory
- 17 filesystem tools available for file operations
- Secure access control prevents unauthorized filesystem access
- No API keys or external services required

## References

### Primary Source

1. **GitHub:** modelcontextprotocol/servers/filesystem. https://github.com/modelcontextprotocol/servers/tree/main/src/filesystem

2. **NPM:** @modelcontextprotocol/server-filesystem. https://www.npmjs.com/package/@modelcontextprotocol/server-filesystem

3. **Model Context Protocol:** https://modelcontextprotocol.io

## Review Schedule

This decision should be reviewed if:
- Official filesystem server is deprecated or abandoned
- Security vulnerabilities discovered in the implementation
- Need for remote filesystem access emerges
- Alternative official servers with better capabilities emerge
