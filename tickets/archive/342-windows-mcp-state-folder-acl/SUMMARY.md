# 342 - Summary

- Result: on Windows `lohuwika-mcp` starts also when the state folder has explicit access entries of other accounts. It
  removes them. The check "exactly one entry, the one of the user" is unchanged. The 5 tests of `mcp_http` pass on
  `windows-latest`, and the whole Windows job is green.
- Merged into: dev. Version impact: Z.
- Last complete progress: `tickets/342-windows-mcp-state-folder-acl/PROGRESS.md` at commit `eb017699`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-28 | Never accept more entries, never weaken the check | security of the token files; that would need a decision of Henry |
| 2026-12-30 | R1: product bug, the count was right | diagnostic CI run 52192138527: the temp folder of the runner gives a new folder 3 explicit entries (SYSTEM, Administrators, the user). `icacls /inheritance:r` removes only inherited entries, `/grant:r` replaces only those of the user |
| 2026-12-30 | `icacls /reset`, then restrict and check again, only when the first try leaves other entries | `/reset` opens the path for a moment to those who have rights on the parent. No token is written before the check passes |

## Tests

| Command | Result |
|---|---|
| CI 52721381589 at `eb017699` | cargo deny, `ubuntu-latest` and `windows-latest` green. Windows: 3800 passed, 0 failed, 20 ignored; `mcp_http` 7 passed (C1) |
| `cargo test --workspace --release --locked --no-fail-fast` at `eb017699` (Linux, local) | 3917 passed, 4 failed, 26 ignored; the 4 are the known `lohuwika-layout --test field` browser tests (no headless Chromium here); they pass in the CI |
| fmt, clippy for Linux and `x86_64-pc-windows-gnu`, `cargo deny check` | pass |

New tests: `only_one_access_entry_is_accepted` (every system), on Windows `explicit_entries_of_others_are_removed`
(positive) and `a_folder_that_cannot_be_protected_is_refused` (negative).

C3: no Windows binary fails any more, so no new ticket.

## Test changes

None.

## Not verified, open points

- C2 in two parts, not as one run: the refusal with `<n> access entries instead of 1` is tested on listings, the
  refusal to use a folder on one whose entries cannot be changed because it is missing. An entry that `icacls` cannot
  remove was not produced on Windows.
- `icacls` in another language was not run. The check counts `:(` and reads no words.
