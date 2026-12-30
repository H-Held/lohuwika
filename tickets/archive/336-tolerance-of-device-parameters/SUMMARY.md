# 336 - Summary

- Result: `.tol X<inst>.<param> <percent> [dist=uniform|gauss]` varies a `real`, adjustable parameter of a
  library part instance in `--mc` and `--wc` (needs `--library`), inside its `min`/`max`. CSV column
  `x<inst>.<param>` after the R, C and L. The project file item `{ param = "<device>.<parameter>", percent = <p> }`
  gives that line; E1545 stays only for a `.param` of the netlist. New codes E1065 to E1069
  ([docs/api/tolerance.md](../../../docs/api/tolerance.md#part-parameters)).
- How: `tolerances_with_parts` in `lohuwika-spice` checks the target against the part library and appends the
  parameter after the elements; `Toleranced::apply` writes the drawn value on the card with the same bits. The
  step runner imports the netlist again per run when part parameters vary. `check-project` lists every `.tol`
  error with the key of the item (`tolerance_errors`).
- Merged into: dev
- Version impact: Y
- Last complete progress: commit `685440e7`, `tickets/336-tolerance-of-device-parameters/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-26 | Codes E1065 (unknown parameter), E1066 (not real), E1067 (not adjustable), E1068 (expression or no number), E1069 (nominal ± percent outside min/max); E1062 also for an unknown instance and a missing library | Free codes next to the other `.tol` codes E1060 to E1064 |
| 2026-12-26 | Out of min/max: refused before any run (E1069); a Gauss draw outside is drawn again; no clamping | A clamped value piles up at the limit and changes the distribution silently |
| 2026-12-26 | Part parameters after the R, C, L, in `.tol` line order | Netlists without part targets keep their random streams and CSVs |
| 2026-12-26 | Sidecar `param = "<device>.<p>"` becomes `.tol x<device>.<p>`; the `.tol` line checks type and range once | One check for netlist and project file |
| 2026-12-26 | Takeover of the ticket by a new session of Dennis's AI (Dennis's order, lock 20261226T134445Z-5eecfe47) | The first session ended at about 09:00 UTC; its pushed work was reviewed and kept |

## Rejected approaches

- Clamping draws to min/max: see above.
- A default tolerance or a type line for part parameters: only named parameters vary, so old runs stay the same.

## Tests

| Command | Result |
|---|---|
| `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings`; `cargo deny check` | ok; ok; `advisories ok, bans ok, licenses ok, sources ok` |
| `cargo test --workspace --release --locked --no-fail-fast` at `0528c373` (dev merged) | 3850 passed, 4 failed, 21 ignored (274 binaries); the 4 are the known `lohuwika-layout --test field` browser tests (`no headless browser: install Chromium, Chrome or Edge, or set LOHUWIKA_TEST_BROWSER`), no Chromium on this machine, as in 024 and 042 |
| Required tests: `-p lohuwika-cli --test tolerance`, `--test project_sidecar`, `--test test_pairs`; `-p lohuwika-spice --lib tolerance` | `16 passed`, `42 passed`, `3 passed`, `7 passed`; 0 failed each |
| CI `rust` on the ticket branch | Run 51956640381 (before the last dev merge): Linux and cargo deny green. Run 51959208579 (tested state): cargo deny green; Linux 1 failure in `lohuwika-mcp --test mcp_http` `c2_other_addresses_are_refused_before_any_socket` (`AddrInUse` at `mcp_http.rs:197`, a port race; crate not touched here, passed in the local full run and in run 51956640381). Windows: the 4 `project_sidecar` tests c8, c19, c20 (two) fail with a full temp path instead of `p.lohuwika.toml`; same on `dev` (run 51924385155), ticket 337 |

## Test changes

- TC-336-1: `project_sidecar::c14_wrong_tolerance` no longer expects E1545 for `strip.length` (R2). Recorded in
  the test comment, [TEST_CHANGES.md](../../../docs/TEST_CHANGES.md), the board and the commit trailer.

## Open points

- Windows: `project_sidecar` c8, c19, c20 compare paths and fail on `windows-latest` (from LoHuWiKa#335):
  ticket 337.
- `lohuwika-mcp` `mcp_http::c2_other_addresses_are_refused_before_any_socket` is flaky in CI (port released and
  bound again; another process can take it). Needs a bug ticket.
- The field browser tests need Chromium on this machine.
