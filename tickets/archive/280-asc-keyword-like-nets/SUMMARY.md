# 280 - Summary

- Result: `lohuwika import asc` no longer takes nets like `vol_p` or `poly_in` in `E` and `G` lines for keywords, also not a
  net called exactly `vol` in place of a net. A state machine with a variable `state` gives E0209 once. Docs:
  [import-asc.md](../../../docs/api/import-asc.md).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/280-asc-keyword-like-nets/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | a keyword ends at a blank, `,`, `=`, a bracket or a quote | so `vol_p`, `cur+` and `freq.x` are names |
| 2026-12-23 | an exact keyword is a net when a plain word and then a value follow (`vol 0 4k7`) | every keyword form has `=`, a bracket or nothing there |
| 2026-12-23 | the words before the keyword are counted with commas as separators too | `G1 a,0 VOL=4k7` kept `4k7`; the rest of the module already splits at commas |
| 2026-12-23 | a variable named `state` is reported only at the column of the state | both messages had the same text |

## Rejected approaches

None.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-spice`, fast tests | 285 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --test import_asc --test state_machines --test test_pairs --test site --test docs_commands --test library_parts`, fast tests | 100 passed; 0 failed |
| C1, C3 with the old sources | `nets_like_keywords`, `asc280_c1_nets_like_keywords`, `variable_named_state_is_reported_once` fail, as wanted |
| C2 with the old sources, blanks between the nets | `keywords_are_no_nets` passes: same text before and after |
| clippy, whole workspace; `cargo fmt --all --check` | clean |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2933 passed 0 failed 17 ignored (batch of 282 280 236 014 016) |

## Test changes

None, only new tests.


## Not verified, open points

- `lohuwika run` takes a net that is called exactly `vol`, `cur`, `value`, ... for the keyword
  (`expression of the form key=... expected`). Seen with `E1 a 0 vol 0 4.7k`. The ticket names only the import; the docs say it.
- Not compared with LTspice: it is not available here.
- Medium and slow tests, Windows and macOS were not run by the ticket agent.
