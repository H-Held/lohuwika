# 242 - Progress

Updated: 2026-12-26 00:30 UTC

## State

Code, tests, docs and example done. All checks C1 to C15 of `eval.md` have tests in
`crates/lohuwika-cli/tests/import_kicad.rs`. Next: merge with full test run.

## Next step

Merge `origin/dev`, full run with the machine lock, SUMMARY, archive, merge into `dev`.

## Decisions and assumptions

- 2026-12-25: shared place of the S-expression reader is a new crate `lohuwika-sexpr`
  without dependencies. `lohuwika-layout` re-exports it as `sexpr`, so its users stay
  unchanged. Reason: `lohuwika-spice` must not depend on `lohuwika-layout`.
- 2026-12-26: reference lists of C2 made with `kicad-cli` of KiCad 10.0.9 (Arch package,
  signature checked). They are test data, not oracle data.
- 2026-12-26: `0` and `gnd` in any case become node 0, because `lohuwika run` takes `gnd`
  as ground. Warning names all of them.
- 2026-12-26: other names that become equal get `_2`, with a warning; never merged.
- 2026-12-26: extra codes E1496 (project file), E1497 (`Sim.*` fields), E1498 (read or write).
- 2026-12-26: library parts only from `[kicad.parts]`; `Sim.*` fields map to SPICE elements
  as in KiCad. Row removed from `docs/OPEN_QUESTIONS.md`.

## Rejected approaches

- `lohuwika-spice` depends on `lohuwika-layout`: pulls board analysis into the netlist
  crate.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test import_kicad` | `test result: ok. 19 passed; 0 failed` |
| `cargo test --release -p lohuwika-cli --test import_asc` | `test result: ok. 25 passed; 0 failed` |
| `cargo test --release -p lohuwika-cli --test examples` | `test result: ok. 10 passed; 0 failed` |
| `cargo test --release -p lohuwika-cli --test test_pairs` | `test result: ok. 3 passed; 0 failed` |
| `cargo test --release -p lohuwika-spice --lib kicad` | `test result: ok. 14 passed; 0 failed` |
| clippy of spice, cli, sexpr, layout, route | clean |

## Test changes

- TC-242-1: `wrong_command_lines` in `tests/import_asc.rs`: `kicad` is a format now, the
  unknown format example is `eagle`. See `docs/TEST_CHANGES.md`.

## Open problems

- `AGENTS.md` crate table lacks `lohuwika-sexpr` (protected file, not changed).
