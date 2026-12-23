# 200 - Progress

Updated: 2026-12-23 07:35 UTC

## State

Done: code, tests, docs, changelog, test pairs. R1 is shown. The speed-up of R2 (C2) is not shown: the machine
was never idle.

## Next step

Run C2 on an idle machine with 8 cores:
`cargo test --release -p lohuwika-cli --test shooting_jobs -- --ignored --nocapture`.

## Decisions and assumptions

- 2026-12-23: each thread builds its own circuit (`Settings::copies`, `CircuitCopies`). `Circuit` holds
  `Box<dyn Fn>` without `Sync`; a bound there breaks the public API, `unsafe` is not allowed there.
  Same way as the runs of `.step` (LoHuWiKa#062).
- 2026-12-23: a copy with another `describe_json` is not used. A wrong circuit must not give wrong numbers.
- 2026-12-23: every period starts from the same captured run (`RunState`), also with one thread. So the bits do
  not depend on what a thread did before. `Engine::fresh` was left over after a failed period; now it is reset.
- 2026-12-23: the period with given steps, the perturbed ones and the check period form one group (`Look`). Helpers
  start with the perturbed periods before it is known that the matrix is needed. If it is not, they
  give up at the next time step. With one thread nothing runs in advance.
- 2026-12-23: for this the size of the perturbation comes from the period with free steps, not from the one with
  given steps. The last printed digit can differ from LoHuWiKa#030 (`buck.cir`, 24-state ladder: at most 1e-9).
- 2026-12-23: threads: `--jobs`, else `--threads`, else the project file, else all allowed cores. At most states + 1.
- 2026-12-23: no new file for the ladder of C2: the test writes it.

## Rejected approaches

- `Sync` bound on `Behaviour`: breaks callers of the crate.
- Perturbed periods only after the base period: the base period then runs alone, against R2.

## Tests

See the table in the summary.

## Test changes

None.

## Open problems

- R2 cannot hold for 16 states and 8 threads when Newton needs 2 iterations: 37 periods of work, at least 8 of them one
  after the other (2 with free steps, 2 x 3 rounds), so at most 4.6 < 4.8. With 32 states the limit is 69 / 12 = 5.8.
