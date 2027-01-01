# 389 - Summary

- Result: `short_no_trip.cir` takes 1.6 s and 49 MB; before 31 s and 1716 MB on the same machine (median of 3, release build).
- Merged into: dev. Version impact: Z.
- Last complete progress: commit `f3bfaf30`.

## Cause

At a short the run goes to small steps, where only capacitor voltages and inductor currents judge a step (LoHuWiKa#160). At 1 % of the
maximum step it left this mode and began again with one Euler step of a tenth of the size. This step was again a small one, the voltages of
the nodes between the inductors refused it, and the mode was on again: 2, 4, 8, 16 ps and back, for 6 us of the run.

Now the Euler step is still judged as a small step, and the mode ends with the first step that is really above 1 %. Same rule in both solvers.

## Which commit made it slow (R2)

The ticket names the batch `fa9546b3`. On this machine its base `410a1b8d` is slow too, so the batch is not the cause here. One run each, release build:

| Commit | Time | Memory |
|---|---|---|
| `84276f2e` (170) | 2.3 s | 42 MB |
| `f2c0aa7c` (223) | 9.3 s | 309 MB |
| `539efd65` (224) | 1.9 s | 42 MB |
| `dc8496c6` (merge of 223 and 224 for 160) | 7.8 s | 309 MB |
| `8cd23ce4` (160: Euler step on leaving) | 26.3 s | 1112 MB |
| `f3995f62` | 26.6 s | 1112 MB |
| `410a1b8d` | 27.2 s | 1112 MB |
| `fa9546b3` | 40.2 s | 1112 MB |

The 1.1 s at `410a1b8d` of the ticket could not be repeated. A possible reason, not checked: the sequence of steps depends on rounding.
The machine was busy, times differ by up to a half; the memory does not.

## Tests

| Command | Result |
|---|---|
| C1: `lohuwika run` of the file, 3 runs before and after | 31.5 s, 1716 MB and 1.56 s, 49 MB |
| C3: `the_step_limit_still_stops_the_run` | passes, unchanged |
| new `t389_the_run_leaves_the_small_steps_again` (at most 200 000 steps) | passes; a 150 000 limit stopped the old program at 69.8 us of 205 us, which needed over 800 000 up to 75 us |
| C4: suite50 `same` | 50 of 50 outputs equal byte for byte |
| C4: suite50, 28 circuits, CPU time, 1 thread, 5 runs each, smallest value | at most 4.7 % more; 4 circuits above 5 % were run again 15 times each: at most 1.1 % |
| all tests of the workspace, release build, at `f3bfaf30` (Linux, local) | 4617 passed, 4 failed (browser), 35 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI 52953841676 at `f3bfaf30` | Linux, Windows, cargo deny: success |

Failed in the full run: only the 4 tests of `lohuwika-layout --test field` that need a browser (they pass in CI).

## Test changes

None. Golden data unchanged.

## Open

The compiled solver still gives up at 184 us (`Newton iteration failed`) and the general one does the run again; both are in the 1.6 s.
The wall times of suite50 `speed` differ too much on this shared machine (0.66 to 3.9) and were not used.
