# 242 - Summary

## Result

`lohuwika import kicad <file.kicad_pro|file.kicad_sch> [-o <file.cir>]` turns a KiCad 10
project into a netlist for `lohuwika run`, read only, without KiCad. Own reader of
`.kicad_sch` (module `lohuwika_spice::kicad`), nets equal to `kicad-cli` of KiCad 10.0.9 in all
six test projects. Models from `[kicad.parts]`, `Sim.*` fields or `Value`; board compare with
W1490. Example `examples/kicad-rc`, docs `docs/api/import-kicad.md`. INT-01 done.

## Decisions

- 2026-12-25: S-expression reader moved to new crate `lohuwika-sexpr` (no dependencies);
  `lohuwika-layout` re-exports it as `sexpr`. Reason: `lohuwika-spice` must not depend on
  `lohuwika-layout`.
- 2026-12-26: reference lists of C2 made with `kicad-cli` of KiCad 10.0.9 (Arch package,
  signature checked). Test data in `crates/lohuwika-cli/tests/data/kicad/`, not oracle data.
- 2026-12-26: `0` and `gnd` in any case become node 0, because `lohuwika run` takes `gnd` as
  ground. One warning names all of them (`warning: nets 'GND' and '0' both become node 0`).
- 2026-12-26: other names that become equal get `_2` with a warning, never merged.
- 2026-12-26: extra codes E1496 (project file), E1497 (`Sim.*` fields or `pins`), E1498
  (cannot read or write). E1490 adds the reason in parentheses. E1491 says `1 symbol` in
  the singular.
- 2026-12-26: `[kicad.parts]` tables take an optional `pins` list (pin order of the part).
- 2026-12-26: library parts only from `[kicad.parts]`; `Sim.*` fields map to SPICE elements
  as in KiCad. Row removed from `docs/OPEN_QUESTIONS.md`.
- 2026-12-26: V1 of the example is not on the board (`on_board no`), so the board has only
  R1 and C1.
- 2026-12-26: `-o` refuses every KiCad ending and every input file (exit 2).
- 2026-12-26: 335 (merged the same day) makes unknown top-level keys of the project file E1500.
  `kicad` added to its `TOP_KEYS`, so `[kicad.parts]` passes `check-project`, `run` and `test`.

## Rejected approaches

- `lohuwika-spice` depends on `lohuwika-layout`: pulls board analysis into the netlist crate.
- `kicad-cli sch export netlist` at run time: needs KiCad installed (ticket decision).

## Tests

Full run on `49458715` (dev merged), machine lock held, 2026-12-26:

| Command | Result |
|---|---|
| `cargo fmt --all --check` | clean |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | clean |
| `cargo deny check` | `advisories ok, bans ok, licenses ok, sources ok` |
| `cargo test --workspace --release --locked --no-fail-fast` | 3782 passed, 4 failed, 21 ignored (270 binaries); the 4 = `lohuwika-layout --test field` c1, c4, c5, c6 `no headless browser: install Chromium, Chrome or Edge, or set LOHUWIKA_TEST_BROWSER`. No Chromium here; merged without them as decided by Dennis (2026-12-21, as 135). CI has Chrome |
| `cargo test --release -p lohuwika-cli --test import_kicad` (in the run) | `test result: ok. 20 passed; 0 failed` |
| `cargo test --release -p lohuwika-spice --lib kicad` | `test result: ok. 14 passed; 0 failed` |

Required tests: all (above). Checks C1 to C15 of `eval.md`: tests `c1_...` to `c15_...` in
`crates/lohuwika-cli/tests/import_kicad.rs`; C2 and C3 also `c2_c3_every_reference_list_equals_kicad`.

## Test changes

- TC-242-1: `wrong_command_lines` in `crates/lohuwika-cli/tests/import_asc.rs`: unknown
  format example `eagle` instead of `kicad`; no-format text `asc or kicad`.

## Open points

- `AGENTS.md` crate table lacks `lohuwika-sexpr` (protected file, not changed).
- Text variables (`${...}`) in labels are not replaced; KiCad 5 `.sch` not read.
- 025 still waits for 021.

## Version impact

Y (new command).

Last full `PROGRESS.md`: commit edad3615.
