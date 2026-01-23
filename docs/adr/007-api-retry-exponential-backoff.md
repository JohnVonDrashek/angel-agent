# ADR 007: API Retry with Exponential Backoff

**Status:** Accepted

**Date:** 2026-01-21

**Decision Makers:** Development Team

---

## Context

When making API calls to OpenAI, the agent can encounter rate limiting errors (HTTP 429 "Too Many Requests"). This is especially common when:

- Making many requests in quick succession
- Using sub-agents that spawn additional API calls
- Hitting quota limits on free or low-tier API plans
- Experiencing temporary API capacity issues

Without retry logic, the agent fails immediately on rate limits, forcing the user to manually retry. This creates a poor user experience and interrupts workflows.

**Current behavior without retry:**
```
Error: stream failed: Invalid status code: 429 Too Many Requests
[Agent stops, user must manually retry]
```

## Decision

We will implement **automatic exponential backoff retry** for OpenAI API calls that encounter rate limiting (429 errors).

**Configuration:**
```rust
const MAX_RETRIES: u32 = 5;
const BASE_DELAY_MS: u64 = 1000;  // 1 second
const MAX_DELAY_MS: u64 = 32000;  // 32 seconds cap
```

**Retry schedule:**
- Attempt 1: Immediate
- Attempt 2: Wait 1 second
- Attempt 3: Wait 2 seconds
- Attempt 4: Wait 4 seconds
- Attempt 5: Wait 8 seconds
- Attempt 6: Wait 16 seconds
- (Total: up to 31 seconds of waiting across 5 retries)

**Implementation:**
```rust
async fn create_stream_with_retry(&self) -> Result<Stream> {
    let mut retry_count = 0;

    loop {
        match self.client.chat().create_stream(request).await {
            Ok(stream) => return Ok(stream),
            Err(e) if is_rate_limit_error(e) && retry_count < MAX_RETRIES => {
                let delay = min(BASE_DELAY_MS * 2^retry_count, MAX_DELAY_MS);
                sleep(Duration::from_millis(delay)).await;
                retry_count += 1;
            }
            Err(e) => return Err(e), // Other errors or max retries hit
        }
    }
}
```

## Rationale

### 1. Industry Standard Pattern

Exponential backoff is the **recommended approach** for handling rate limits across major APIs:

- **OpenAI API docs:** "We recommend using exponential backoff for retries"
- **Google Cloud:** Default retry strategy
- **AWS:** Built into SDKs (boto3, AWS SDK)
- **Stripe:** Documented best practice

### 2. Why Exponential vs Linear?

**Exponential backoff (chosen):**
```
1s → 2s → 4s → 8s → 16s
```
- Backs off quickly if API is heavily loaded
- Gives API time to recover from capacity issues
- Prevents "thundering herd" when many clients retry simultaneously

**Linear backoff (rejected):**
```
1s → 1s → 1s → 1s → 1s
```
- Doesn't adapt to API load
- May keep hitting rate limits
- Can overwhelm API during capacity issues

### 3. Retry Only on Rate Limits

**Retryable errors (automatic retry):**
- 429 Too Many Requests
- OpenAI rate limit errors

**Non-retryable errors (fail immediately):**
- 400 Bad Request (malformed input)
- 401 Unauthorized (invalid API key)
- 403 Forbidden (insufficient permissions)
- 500 Internal Server Error (API bug)

Rationale: Only rate limits benefit from waiting and retrying. Other errors won't be fixed by waiting.

### 4. Configuration Values

**MAX_RETRIES = 5:**
- Balances persistence vs user patience
- Total wait time: up to 31 seconds (1+2+4+8+16)
- Most rate limits resolve within 2-3 retries

**BASE_DELAY_MS = 1000 (1 second):**
- OpenAI rate limits typically reset within 1-60 seconds
- Starting with 1 second gives quick recovery for brief limits

**MAX_DELAY_MS = 32000 (32 seconds):**
- Prevents infinite wait times
- Caps exponential growth at reasonable level
- User won't abandon agent if max single wait is 32s

### 5. User Feedback

**Transparent retry messaging:**
```
⚠ Rate limit hit (429). Retrying in 2s... (2/5)
```

**Benefits:**
- User knows agent is working, not stuck
- Shows progress toward resolution
- Indicates when to expect response

## Alternatives Considered

### 1. No Retry (Current State)

**Approach:** Fail immediately on 429, require manual retry

**Rejected because:**
- Poor user experience
- Interrupts workflows
- User must understand rate limiting to know when to retry
- Sub-agents fail permanently instead of recovering

### 2. Fixed Delay Retry

**Approach:** Wait same amount (e.g. 5 seconds) between each retry

**Rejected because:**
- Doesn't adapt to API load
- May wait too long for brief rate limits
- May not wait long enough for sustained rate limits
- Not industry standard

### 3. Jittered Exponential Backoff

**Approach:** Add randomness to delays to prevent synchronized retries

**Example:** delay = (2^n * 1000) + random(0, 1000)

**Considered but rejected:**
- Useful for distributed systems with many clients
- Angel Agent is single-user CLI, not distributed
- Added complexity without clear benefit
- May implement later if needed

### 4. Retry on All Errors

**Approach:** Retry on any API error, not just 429

**Rejected because:**
- Most errors won't be fixed by retrying
- Wastes time retrying non-transient failures
- Could mask bugs (repeatedly retrying on 400 Bad Request)

## Consequences

### Positive

- ✅ **Automatic recovery** - Agent handles rate limits without user intervention
- ✅ **Better UX** - Transparent retry with progress indicators
- ✅ **Industry standard** - Follows OpenAI and cloud provider best practices
- ✅ **Sub-agent resilience** - Sub-agents can recover from rate limits
- ✅ **Configurable** - Easy to tune MAX_RETRIES and delay constants

### Negative

- ⚠️ **Increased latency** - Retries add up to 31 seconds wait time
- ⚠️ **Silent quota exhaustion** - May not surface underlying quota issues
- ⚠️ **Longer apparent hangs** - Agent may appear stuck during long retries

### Trade-offs

**Automatic vs Manual Retry:**
- **Choice:** Automatic with visible feedback
- **Benefit:** Better UX, no user action required
- **Cost:** User can't abort retry sequence (except Ctrl+C)

**Retry Count:**
- **Choice:** 5 retries (up to 31s total wait)
- **Benefit:** Most rate limits resolve within this window
- **Cost:** May wait too long for permanent quota exhaustion

**Error Specificity:**
- **Choice:** Only retry 429 errors
- **Benefit:** Fast-fail on non-transient errors
- **Cost:** May miss other retryable errors (e.g., 503 Service Unavailable)

## Critical Fix: Mid-Stream Error Handling

**Initial Implementation Bug:**

The initial implementation only wrapped **stream creation** in retry logic:

```rust
// BUG: Only retries stream creation, not processing
async fn create_stream_with_retry() -> Result<Stream> {
    // Retry loop here
    self.client.chat().create_stream(request).await // <-- Only this is retried
}

pub async fn chat() {
    let stream = create_stream_with_retry().await?;
    while let Some(result) = stream.next().await {
        let response = result?; // <-- 429 here NOT retried!
    }
}
```

**Problem:** OpenAI can return 429 errors **mid-stream** (after stream creation succeeds but during token generation). These weren't caught by retry logic, causing immediate failures.

**Fix:** Wrap the **entire request** (creation + processing) in retry logic:

```rust
async fn execute_chat_request_with_retry() -> Result<(String, Vec<ToolCalls>)> {
    loop {
        let stream = self.client.chat().create_stream(request).await?;
        
        // Process stream with error handling
        match process_stream(stream).await {
            Ok(result) => return Ok(result),
            Err(e) if is_rate_limit(e) => {
                // Retry ENTIRE request (creation + processing)
                sleep(backoff_delay).await;
                continue;
            }
            Err(e) => return Err(e),
        }
    }
}
```

**Impact:** Now catches 429 errors at **any point** during the request:
- ✅ Stream creation fails with 429 → Retry
- ✅ Mid-stream 429 during token generation → Retry
- ✅ Sub-agents hitting rate limits → Retry

This was critical for sub-agent delegation, where nested API calls frequently hit rate limits.

## Implementation Details

### File Changes

**src/agent.rs:**

**Added constants:**
```rust
const MAX_RETRIES: u32 = 5;
const BASE_DELAY_MS: u64 = 1000;
const MAX_DELAY_MS: u64 = 32000;
```

**Added import:**
```rust
use tokio::time::{sleep, Duration};
```

**Added method:**
```rust
async fn execute_chat_request_with_retry(&mut self) -> Result<(String, Vec<ToolCalls>)> {
    // Retry loop wrapping ENTIRE request (creation + processing)
    // Catches 429 errors at any point during request
    // Returns (assistant_message, tool_calls) tuple
    // Prints user-friendly progress messages during retries
}
```

**Modified chat():**
```rust
// Before:
let mut stream = self.client.chat().create_stream(request).await?;
while let Some(result) = stream.next().await {
    // Process stream (no retry here - BUG!)
}

// After:
let (assistant_message, tool_calls) = self.execute_chat_request_with_retry().await?;
// Entire request retried on 429, whether during creation or streaming
```

### Error Detection

**Rate limit detection:**
```rust
let is_rate_limit = e.to_string().contains("429") ||
                   e.to_string().contains("Too Many Requests");
```

**Why string matching?**
- async_openai error type doesn't expose HTTP status code directly
- String matching on error message is reliable for 429 detection
- Matches both "429" status code and "Too Many Requests" text

### Exponential Backoff Calculation

```rust
let delay = std::cmp::min(
    BASE_DELAY_MS * 2_u64.pow(retry_count),
    MAX_DELAY_MS
);
```

**Delay sequence:**
- retry_count=0: 1000ms (1s)
- retry_count=1: 2000ms (2s)
- retry_count=2: 4000ms (4s)
- retry_count=3: 8000ms (8s)
- retry_count=4: 16000ms (16s)
- retry_count=5+: 32000ms (32s, capped)

## Future Enhancements

### 1. Adaptive Retry Headers

**Enhancement:** Use OpenAI `Retry-After` header if provided

**Implementation:**
```rust
if let Some(retry_after) = response.headers.get("Retry-After") {
    let delay = parse_retry_after(retry_after);
    sleep(Duration::from_secs(delay)).await;
}
```

**Benefit:** API tells us exactly how long to wait

### 2. Retry Budget

**Enhancement:** Track retry count across entire session

**Implementation:**
```rust
struct Agent {
    retry_budget: Arc<AtomicU32>, // Shared across sub-agents
}

// Fail if total retries exceed budget (e.g., 20)
if retry_budget.load(Ordering::Relaxed) >= MAX_TOTAL_RETRIES {
    return Err("Retry budget exhausted - check API quota");
}
```

**Benefit:** Prevents infinite retry loops across sub-agents

### 3. Retry Metrics

**Enhancement:** Log retry statistics

**Data collected:**
- Total retries per session
- Avg delay per retry
- Success rate after retries
- Most common retry reasons

**Benefit:** Helps diagnose API issues and tune retry parameters

### 4. Circuit Breaker

**Enhancement:** Stop retrying if API is consistently failing

**Implementation:**
```rust
// If last 5 requests all hit rate limits, stop retrying
if consecutive_rate_limits >= 5 {
    return Err("API appears overloaded - stopping retries");
}
```

**Benefit:** Prevents wasting time when API is down

## Testing

**Manual test scenario:**
1. Set low OpenAI rate limit (or use free tier)
2. Spawn multiple sub-agents rapidly
3. Observe retry behavior:
   - Should print "⚠ Rate limit hit (429)" messages
   - Should show exponential backoff delays
   - Should eventually succeed or hit max retries

**Expected output:**
```
⚠ Rate limit hit (429). Retrying in 1s... (1/5)
⚠ Rate limit hit (429). Retrying in 2s... (2/5)
⚠ Rate limit hit (429). Retrying in 4s... (3/5)
[Success after retry 3]
```

## Review Schedule

This decision should be reviewed if:
- Users report long wait times due to retries
- OpenAI changes rate limiting behavior
- Need to support other LLM APIs with different retry requirements
- Retry budget concerns emerge from usage patterns

## References

### Best Practices

1. **OpenAI API Docs:** "Rate Limits" - https://platform.openai.com/docs/guides/rate-limits
   - Recommends exponential backoff with jitter
   - Suggests max delay of 60 seconds

2. **Google Cloud Retry Guide:** https://cloud.google.com/architecture/rate-limiting-strategies
   - Exponential backoff as default strategy
   - Recommended for 429 and 503 errors

3. **AWS SDK Retry Logic:** https://aws.amazon.com/blogs/architecture/exponential-backoff-and-jitter/
   - Detailed analysis of backoff strategies
   - Performance comparison: exponential > linear > immediate

### Related ADRs

- ADR 001: Tool Output Truncation (also optimizes for API cost)
- ADR 006: Sub-Agent Delegation (makes retry more critical due to nested API calls)
