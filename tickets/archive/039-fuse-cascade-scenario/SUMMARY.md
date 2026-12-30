# 039 - Summary

- Result: `lohuwika layout scenario <file.toml>` runs a current through parallel fuses of a board until they blow, with the heat of the board. Example `examples/fuse-cascade` with three scenarios.
- Merged into: dev. Version impact: Z.
- Last complete progress: `tickets/039-fuse-cascade-scenario/PROGRESS.md` at commit `3d55ddad`.

## Results

| Scenario | Result | Runtime, median of 3 |
|---|---|---|
| `sym`, 200 A, 10 fuses, screw centred | no blow in 600 s; 20 A each within 1 %; board at most 68.3 °C | 60 s |
| `edge`, 300 A, 10 fuses, screw at fuse 1 | F1 at 4.643 s with 30.33 A, then F2 to F10 in order until 4.694 s | 30 s (limit 30 min) |
| `n8`, 300 A, 8 fuses, screw centred | all blow at 1.10 s, from the middle outwards | 14 s |

Linux, 4 cores, the three at the same time; `log.csv` the same bytes in all three runs.

## Proven and assumed fuse values

| Value | Status |
|---|---|
| time windows at 1.1, 1.35, 1.6, 2, 3.5 × rated current | quoted from ISO 8820-3 in public datasheets; the standard was not read |
| `r_cold`, `r_th`, `c_th`, element of zinc (`t_melt`, `tempco`) | assumed (own fit of 038 into the windows) |

Report, standard output and docs say so for every value. No value was added here. No fuse was measured.

## Decisions

| When | What and why |
|---|---|
| 2026-12-30 | Screw about 100 mm away from the fuses. Closer, a centred screw does not give equal currents within 1 % |
| 2026-12-30 | Fuse element solved exactly over each step, at most 10 K per step. First blow of `edge`: 0.8 % later with steps of 0.02 s, 1.4 % later with a grid of 1 mm |
| 2026-12-30 | C4 with copper of 7 mm instead of a changed solver: equal currents, no blow, the check of `edge` fails |
| 2026-12-30 | `edge` needs the heat of the board: without it (C3) no fuse blows. F1 carries 30.33 A at its blow; the element holds about 30.5 A for ever at 25 °C |
| 2026-12-30 | C9: the test holds the blow times of Linux; CI runs it on Windows with the limit of 1 % |

## Tests

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `3d55ddad` (Linux, local) | 4290 passed; 4 failed; 26 ignored. The 4 are browser tests of `lohuwika-layout --test field`: no Chromium on this computer, they pass in CI |
| CI 52790907227 at `3d55ddad` | Linux, Windows, cargo deny: success |
| fmt, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo deny check` | pass (CI) |

## Test changes

None.

## Not verified, open points

- Real fuses and a real board: needs hardware.
- Runtime on Windows was not measured on its own; the test limit of 30 min holds in CI.
- Arc, molten metal and fire are not in the model.
