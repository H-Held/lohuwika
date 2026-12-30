# 218 - Summary

- Result: `.temp`, `--temp` and `.dc temp` set the circuit temperature. Resistors (`tc1`, `tc2`, `tnom`), diodes, MOSFETs, parts with
  `temp` and `temper` in expressions follow it. Devices without a temperature give a notice.
- Merged into: dev, in one batch with 037, 083, 178. Version impact: Y.
- Last complete progress: `tickets/218-temperature-effects/PROGRESS.md` at commit `11122638`.

## Decisions (all 2026-12-23)

| What | Why |
|---|---|
| `--temp` wins over `.temp`, notice when they differ; only `run` has it | a command line is the later choice |
| Wrong `--temp`: E0510 with exit code 2; exactly -273.15 is E0510 too | like every wrong command line; `T` = 0 K divides by zero |
| `.dc temp` builds the circuit again per point and wins over both, with a notice | every value can depend on it |
| MOSFET `kp` and `vto` as in ngspice level 1, `phi` default 0.6 V | sources in `docs/api/temperature.md` |
| A part with a drive in degC keeps its elements at 27 degC, notice | it models its temperature itself; else `.temp 85` raised an LED voltage by 0.15 V |
| BJT, switches and parts without a temperature: notice, unless 27 degC | no silent wrong result |
| `--mc` and `--wc` also change resistors with `tc1=` | they would be left out silently |
| The result cache has the temperature in its key | old entries are misses once |
| E0510 and E0511 are only in the docs, not in `lohuwika-libcheck explain` | that table has library codes only |

## Rejected approaches

- New field in `FlattenOptions`: breaks every program that writes all fields. Now `flatten_at`.

## Tests

| Command | Result |
|---|---|
| `cargo test --workspace --release --locked --no-fail-fast` at `3cacef9d` (batch of 037, 083, 178, 218 on `dev` with 113 and 342; Linux, local) | 4127 passed, 4 failed, 26 ignored; the 4 are the known `lohuwika-layout --test field` browser tests (no headless Chromium here); they pass in the CI |
| CI 52725063173 at `3cacef9d` | cargo deny, `ubuntu-latest` and `windows-latest` green |
| fmt, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo deny check` | pass (CI) |
| programs before (113 on `dev`) and after the batch, `run` of all netlists of the repository in 3 step modes | 168 netlists x 3: 480 runs byte-identical, 3 differ as wanted (`examples/pcb-coil`, `.board` is new), 20 did not end within 6 s in both and are not compared, 1 near that limit was compared with more time: same |
| `git diff origin/dev -- engine-golden` (C10) | empty |

C1 to C14: `lohuwika-spice/tests/temperature.rs`, `lohuwika-cli/tests/temperature.rs`.

## Test changes

- TC-218-1 (`temperature_of_the_thermal_noise`), TC-218-2 (`temperature_changes_only_what_depends_...`): both checked the old
  refusal or warning. Evidence: `docs/TEST_CHANGES.md`.

## Not verified, open points

- No comparison with ngspice: not available here.
- `.op` has 1e-12 S from every node to ground besides GMIN; C1, C4 and C6 subtract this term too.
- `import asc` still writes `.temp` as a comment (326). It can stay a line now.
