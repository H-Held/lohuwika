# 335 - Summary

- Result: project file format 1.0 ([docs/api/project.md](../../../docs/api/project.md)). `[[devices]]` on nets or
  KiCad connector pins (`kicad_netlist`, the KiCad netlist export), their `stimulus`, `[[sweep]]`, `[tolerance]`,
  `format_version`. `lohuwika run <project>`; `lohuwika test` with devices, test `stimulus`, device probes
  (`fan.speed`, `v(fan.x)`, `i(fan.v12)`) and `limit_violations`; new `lohuwika check-project [--library <dir>]...
  [--json]`. Codes E1500 to E1548. Example `examples/fan-board` (KiCad schematic, export, battery, fan, LED strip).
- How: the project file becomes netlist lines (`X` card, `.stim`, `.param`, `.step`, `.tol`) added at the end of the
  netlist by a thread-local overlay of `read_spice_file` (`with_project_lines`, `lohuwika-spice`). Every path of `run`
  (step, Monte Carlo, cache, parts) reads them; results equal the hand-written netlist byte for byte (C1, C3, C7,
  C11, C13).
- Merged into: dev
- Version impact: Y
- Last complete progress: commit `28851eb4`, `tickets/335-sidecar-devices-stimulus-sweep/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-26 | One agent, no team | All parts share one reader and one line generator (`sidecar/mod.rs`); a split puts several agents in the same file |
| 2026-12-26 | Table `[[devices]]`; `[[instances]]` (SPEC 17 preview) is E1500 with a hint | "device" is the word of INT-09 and studio#020 |
| 2026-12-26 | Pins from the KiCad netlist export, net name without leading `/`, lower case | The only stable KiCad file with pin-to-net data that needs no KiCad; LoHuWiKa#242 can add the schematic later |
| 2026-12-26 | Device parameters swept through a global `.param <device>_<param>` | Reuses `.step` as is; same CSV column rule |
| 2026-12-26 | Tolerance of device parameters refused (E1545), follow-up LoHuWiKa#336 | `--mc`/`--wc` vary only R, C, L; deviation from R7 |
| 2026-12-26 | `[[sweep]]` with `[tolerance]` refused by `run` (E1547), accepted by `check-project` and `test` | As `--mc` with `.step` |
| 2026-12-26 | Format version in `check-project --json` (`project_format`), not in `--version --json` | That object has a fixed field set (`tests/version.rs`); a change there is a test change for no gain |
| 2026-12-26 | Probe `<x>.<y>` with no device `x`: E1440 with the old text `probe '<p>' must be v(<node>) or i(<device>)` | Keeps E1440 texts and `test_cmd::c9_invalid_tests` unchanged (R11, C18) |
| 2026-12-26 | Run errors found after the project file (import, `.stim` files, `.tol`) keep the format of `lohuwika run`; `check-project` gives them with key path | One error format per command; no second import in `run` |
| 2026-12-26 | No `lohuwika explain` exists; the code table in project.md (text, cause, fix) is the explain text | C17 "where explain exists" |

## Rejected approaches

- Temporary netlist file with the extra lines: wrong file names in messages, `.stim` paths relative to the wrong folder.
- Global (process-wide) overlay: in-process tests run in parallel threads.

## Tests

| Command | Result (summary line) |
|---|---|
| `flock .../fulltest.lock cargo test --workspace --release --locked --no-fail-fast -j 4` (state `90902e7d`) | 3742 passed, 7 failed, 21 ignored: 4 known `lohuwika-layout --test field` (no headless Chromium), `project_sidecar::c18` (bug in the new test), `test_cmd::c1_c2_doc`, `test_cmd::c9_invalid_tests` (see below) |
| `cargo test --release --locked --no-fail-fast -p lohuwika-cli` after the fixes (no other crate depends on it) | 1841 passed, 0 failed, 12 ignored |
| `cargo clippy --workspace --all-targets --locked --release -- -D warnings`; `cargo fmt --all --check` | clean |
| C22 by hand: `lohuwika test` (text, `--json`, durations removed) on the 9 project files of `tests/fixtures/test_cmd`, `lohuwika run` of every example, binary of `523b5920` against this branch | 18 of 18 and 9 of 9 equal |

The two `test_cmd` failures came from this branch, the tests stay unchanged: the doc sentence on stable keys was
restored in `docs/api/test.md`, and `fan.speed` without a device `fan` keeps its old E1440 text.

## Test changes

None.

## Not verified, open points

- Linux only; Windows and macOS in CI.
- `check-project` under 1 s: checked in release (`c19`, `c20`), example about 0.3 s.
- KiCad files of the example are hand-written (no `kicad-cli` on this machine); not opened in KiCad 10.
- `[simulation]` of `lohuwika run <project>` is still read from `<netlist stem>.lohuwika.toml`, as before.
- Cleanup: 329-cleanup is open, so no new cleanup ticket.
