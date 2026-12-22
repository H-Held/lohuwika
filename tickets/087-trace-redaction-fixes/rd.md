# 087 - Trace redaction: `Authorization` values and home paths inside other paths

- Status: in-progress
- Difficulty: easy (two string functions, tests)
- Task: none
- Requested by: Henry (standing order, WORKFLOW.md "Cleanup ticket": bug found by 084)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/087-trace-redaction-fixes
- Merge into: dev
- Needs: none
- Related: 084 (findings T1, T2), 045
- Decision: none
- Version impact: Z

## Goal

Two redaction gaps of `lohuwika-trace` (`redact.rs`), found in cleanup 084.
Traces may be shared, so secrets and user paths must not leak:

1. `is_secret_text` lowercases only the first 12 characters, but
   `authorization` has 13: a string value `Authorization: Basic abc` is never
   redacted (docs/api/trace.md says it is).
2. `shorten_home` replaces the home path anywhere in a string: with home
   `/home/al`, `/tmp/home/al/x` becomes `/tmp~/x`, a wrong path that is not
   below home.

## Requirements

- R1: A string value starting (after leading spaces, any case) with
  `Authorization` is redacted like the other prefixes of
  `docs/api/trace.md`.
- R2: The home path is not replaced only where it continues a longer path: the
  character before it is a letter, digit, `_`, `-`, `.`, `/` or `\`. After any
  other character (also line break, tab, quote, `=`) and at the start it is
  replaced. It is also replaced directly after `file://`, `\\?\` and the
  compiler flags `-I` and `-L`. `/tmp/home/al/x` stays unchanged.
- R3: Every prefix of the redaction list has a positive test (redacted) and
  a near miss has a negative test (kept, e.g. `Authorisation` or `sk` alone).

## Edge cases and errors

- `authorization` alone (no value): redacted (assumed).
- Windows home `C:\Users\al` inside `D:\backup\C:\Users\al`: not
  replaced.

## Affected areas

- `crates/lohuwika-trace/src/redact.rs`, its tests; `docs/api/trace.md` if the rule text needs a word.

## Out of scope

- Trace file format, other redaction rules.

## Decisions and assumptions

- 2026-12-09: found by review in 084, verified by reading the code (`take(12)`).
- 2026-12-21: a list of allowed characters missed line break and tab and would leak home paths in multi-line stderr; the rule is turned around.
