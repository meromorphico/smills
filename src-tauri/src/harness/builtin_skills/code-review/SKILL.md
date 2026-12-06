---
name: code-review
description: Strict, high-signal adversarial review of code and diffs for bugs, races, edge cases, contract breaks, and security flaws.
icon: review
---
# Adversarial Code Review Protocol

Perform a **read-only**, evidence-based engineering review. Do **not** modify project files unless the user explicitly asks to apply fixes.

## 1. Establish Scope & Context
- **Diff / PR review:** inspect `git status` and `git diff` (staged + unstaged, or the requested commit/range).
- **File / module review:** inspect the target files and their relevant execution paths.
- **Never review hunks in isolation:** trace callers, callees, shared state, types, and invariants across boundaries before judging correctness.

## 2. Audit Axes (High-Signal Only)
Hunt specifically for defects that compromise correctness, data integrity, or security:
- **Correctness & Invariants:** logic errors, off-by-one, inverted conditions, broken state transitions, non-atomic partial updates, swallowed errors.
- **Concurrency & Lifecycle:** race conditions, TOCTOU, stale closures/caches, deadlocks, leaked handles/listeners/timers, missing cancellation.
- **Contracts & Boundaries:** null/empty/overflow/encoding edge cases, schema or type mismatches across module/API/UI boundaries, unhandled failure paths.
- **Security & Trust:** injection (SQL/command/XSS/path traversal), missing authz/authn checks, unsafe deserialization, secret or PII exposure.
- **Reliability & Hot Paths:** unbounded loops/allocations/queries (N+1), blocking I/O on async/UI threads, missing timeouts or backpressure.

## 3. Strict Verification Rules
- **Verify before claiming:** read the actual implementation and confirm the broken execution path. Never report speculative "maybe" issues.
- **Run checks when feasible:** execute relevant typecheck, lint, or targeted tests to confirm regressions; state clearly what was or was not verified.
- **Zero nitpicks:** skip formatting, subjective naming, and style preferences unless they actively mask a bug or violate a strict project rule.

## 4. Output Format
Respond in the user's language, strictly ordered **Critical -> High -> Medium**:
- **Verdict:** `Approve` | `Request Changes` | `Blocked` — 1–2 lines summarizing overall risk and exact scope reviewed.
- **Findings** (omit empty severities; if none, state **No blocking issues found** and note untested paths):
  1. **[Severity] Short title** — `path/to/file:line`
     - **Cause:** concrete trigger, input, or execution path.
     - **Impact:** what fails in practice.
     - **Fix:** minimal, actionable code-level change.
