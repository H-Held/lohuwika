# 039 - Fuse cascade scenario - Eval

## Setup

`cargo build --release --locked --workspace`. Generate board:
`cargo run --release --locked -p lohuwika-layout --example make_fuse_board`.
Run on a machine without other load.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R2 | positive | `lohuwika layout scenario examples/fuse-cascade/sym.toml` | exit 0; no fuse blew in 600 s; currents 20 A ± 1 % |
| C2 | R3 | positive | `edge.toml` | first blow = fuse 1; order as R3; all 10 blew before 600 s |
| C3 | R3 | negative | `edge.toml` with fuse model ambient hook off (config `ambient_from_board = false`) and copper tempco 0 | report differs from C2 (blow times change); shows coupling is active |
| C4 | R3 | negative | temporary copy: solver splits current equally over the fuses (copper resistance ignored) | C2 test fails (30 A each: no blow, or all in the same step, so no order from fuse 1); shows the test needs the real current split |
| C5 | R4 | positive | C2 log and report | after each blow but the last: Σ fuse currents = 300 A ± 0.1 %; blown fuse current < 10⁻⁶ A; temperature rise over time in report; energy balance of 037 R6 holds |
| C6 | R5 | positive | `n8.toml` (300 A) | all 8 blew within 600 s |
| C7 | R5 | negative | `n8.toml` with 180 A (22.5 A each) | no blow in 600 s |
| C8 | R6 | positive | any run | `report.md` with blow table, plots exist |
| C9 | R7 | positive | C2 on Windows and Linux | same blow order; blow times within 1 % |
| C10 | R1 | positive | run `make_fuse_board` twice | byte-identical board and config: 10 fuse footprints regular 25 A, pitch 20 mm, 70 µm on both layers |
| C11 | R1 | negative | temp copy with a hand-moved fuse footprint, compare with generator output | difference is detected |
| C12 | R2 | negative | `sym.toml` with the screw moved 20 mm off centre | the 1 % current equality check fails |
| C13 | R3 | negative | `edge.toml` with the screw centred, still 300 A | first blow later than in C2 or none; fuse 1 is not the first to blow |
| C13 | R4 | negative | feed the R4 check a log with 10⁻³ A through a blown fuse | check fails and names the fuse |
| C14 | R6 | negative | `lohuwika layout scenario missing.toml` | exit not 0, error names the file, no `report.md` |
| C15 | R7 | negative | runtime check of C9 with the limit set to 1 s (temp copy) | test fails and prints the runtime |

## Required tests

- all, including `speed_slow`.

## Done when

- All checks pass on Windows and Linux. Runtimes (median of 3) in `SUMMARY.md`.
