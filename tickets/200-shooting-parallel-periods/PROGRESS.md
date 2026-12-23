# 200 - Progress

Updated: 2026-12-23 14:30 UTC

## State

Done: code, tests, docs, changelog, test pairs. `dev` with 299 and 031 is merged. R1 is shown, also against the code
without this ticket. The speed-up of C2 with 8 threads is not shown: this machine has only 4 cores (8 threads).

## Next step

Decision about C2 (`decisions/open/2026-12-23-200-speed-up-8-cores.md` on `dev`). C2 needs an idle machine with 8 physical
cores: `cargo test --release -p lohuwika-cli --test shooting_jobs -- --ignored --nocapture`.

## Decisions and assumptions

- 2026-12-23: each thread builds its own circuit (`Settings::copies`, `CircuitCopies`). `Circuit` holds
  `Box<dyn Fn>` without `Sync`; a bound there breaks the public API, `unsafe` is not allowed there.
  Same way as the runs of `.step` (LoHuWiKa#062).
- 2026-12-23: a copy with another `describe_json` is not used. A wrong circuit must not give wrong numbers.
- 2026-12-23: every period starts from the same captured run (`RunState`), also with one thread. So the bits do
  not depend on what a thread did before. `Engine::fresh` was left over after a failed period; now it is reset.
- 2026-12-23: the size of the change of a state comes from the period with given steps, noted at the ends of these steps, as
  without this ticket. So the perturbed periods wait for that period. Next to it run the check period and the
  states whose size is probably the smallest one; a wrong guess is simulated again. With one thread nothing runs in
  advance.
- 2026-12-23: threads: `--jobs`, else `--threads`, else the project file, else all allowed cores. At most states + 1.
- 2026-12-23: no new file for the ladder of C2: the test writes it.

## Rejected approaches

- `Sync` bound on `Behaviour`: breaks callers of the crate.
- Size of the change from the period with free steps, so that all periods start together (first version): other bits than without
  this ticket. 19 of 66 runs differed. In 5 of 28 circuits the number of rows changed, away from steep edges values differed by up
  to 2e-3 of their column.
- Start all periods with a guessed size and repeat the wrong ones: the guess has to be right to the last bit, and the period
  with free steps is solved with another accuracy. So most sizes above 1 V or 1 mA would run twice. Not measured.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-core` (lib, golden, invariants, shooting, sim, stepwise) | 282 passed; 0 failed; 2 ignored |
| `cargo test --release -p lohuwika-cli --test shooting_jobs` (C1, C3, C4, C5) | 7 passed; 0 failed; 1 ignored (C2) |
| `cargo test --release -p lohuwika-cli` (lib, cache, docs_commands, measure, period_cache, progress, ratings, shooting, shooting_auto, steady, step, test_pairs) | 317 passed; 0 failed; 4 ignored |
| `core/shooting::threads_give_the_bits_of_one_period_after_the_other`: 3 circuits, 1, 2, 3 and 8 threads against stored values of the code without this ticket | equal; the old rule gives other bits in all 3 circuits |
| 63 runs with `--shoot`, program without this ticket against 1, 2, 3, 4 and 8 threads (315 runs): output, messages, exit code | 0 differ |
| 36 runs without `--shoot` (28 of them with `--steady`) and 64 with `--period-cache`, the same comparison | 0 differ |
| clippy, whole workspace; fmt | clean |

### Speed

The shooting alone, RC ladder with a pulse source, no LTO. This machine has 4 cores with 8 threads, so its lines for 8 threads say
nothing about 8 cores.

Old rule, other builds paused:

| States | 2 threads | 4 threads | 8 threads |
|---|---|---|---|
| 16 | 1.69 x | 2.36 x | 2.1 x |
| 32 | 1.76 x | 2.55 x | 2.4 x |

Cost of the same bits: old and new rule in turn, median of 15 runs of the test (each a median of 5), load average about 18:

| States | Threads | Old rule | New rule | Cost |
|---|---|---|---|---|
| 16 | 1 | 0.080 s | 0.079 s | -2 % |
| 16 | 2 | 0.050 s, 1.58 x | 0.050 s, 1.59 x | 0 % |
| 16 | 4 | 0.034 s, 2.32 x | 0.035 s, 2.24 x | +4 % |
| 16 | 8 | 0.030 s, 2.63 x | 0.031 s, 2.53 x | +4 % |
| 32 | 1 | 0.259 s | 0.252 s | -3 % |
| 32 | 2 | 0.148 s, 1.73 x | 0.146 s, 1.75 x | -1 % |
| 32 | 4 | 0.092 s, 2.77 x | 0.102 s, 2.50 x | +11 % |
| 32 | 8 | 0.072 s, 3.56 x | 0.074 s, 3.44 x | +3 % |

With one thread both do the same work: differences of a few per cent are noise. The factors are against the median of one
thread. The machine was busy, so they are no proof for an idle one.

## Test changes

None.

## Open problems

- R2 cannot hold for 16 states and 8 threads when Newton needs 2 iterations: 37 periods of work, at least 8 of them one
  after the other (2 with free steps, 2 x 3 rounds), so at most 4.6 < 4.8. With 32 states the limit is 69 / 12 = 5.8. The new
  order (size first, then 16 / 8 or 32 / 8 rounds) has the same limits.
- A period that ends with an error can leave `Engine::fresh` set. Without this ticket the next period starts with it, here it
  is reset. Only the step limit within a repeated step can do this; no such run was found.
