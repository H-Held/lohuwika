# 332 - ESP32-S3 demo: boot of the real firmware now ends at 53 ms - Eval

## Setup

lohuwika-emu checkout at `dev` (c7fd1e4 or later) with `downloads/` (QEMU from
`scripts/build-qemu.sh`, firmware from `scripts/build-examples-esp32.sh`),
`cargo build --release --locked` there.

```sh
export LOHUWIKA_EMU=<emu checkout>/target/release/lohuwika-emu
export LOHUWIKA_EMU_ROOT=<emu checkout>
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R3 | positive | `cargo test --release --locked -p lohuwika-cli --test esp32_demo -- --ignored --test-threads=1` | 3 passed |
| C2 | R1 | negative | C1 with the old `circuit.cir` (step 48 ms, `.tran 70m`) | `c01_c03_c05_demo_firmware` fails with `GPIO2: 17 edges, expected 20 or more` and `GPIO43: no line 'tick 2'` |
| C3 | R2 | positive | `cargo test --release --locked -p lohuwika-cli --test esp32_demo` | all pass |
| C4 | R3 | negative | `c06_changed_expected_value_is_found` | passes: a changed `value` in `expected.json` is still found |
| C5 | R3 | negative | `git diff` of `expected.json` | only `time` and `duration_ms` lines changed |
| C6 | R4 | positive | `readme_matches_expected_json` | passes |

## Required tests

- `cargo test --release --locked -p lohuwika-cli --test esp32_demo`
- C1 with the real firmware.

## Done when

- All checks and required tests pass, and the emu CI job "Emulators" is green
  on emu `dev`.
