# 169 - Summary

- Result: a leakage current through a blocked diode string runs. The smallest step gets one attempt with 200 Newton iterations before an adaptive run stops.
- Merged into: dev
- Version impact: Z
- Last complete progress: commit `9a29828`, `tickets/169-newton-fail-t0-current-source-diode-string/PROGRESS.md`

## Cause

The operating point is not found, so the run starts from 0 V (warning as before). The nodes inside the
diode string have no capacitance: they must move about 7 V in the first step, however short it is. One
Newton iteration moves a junction by at most 0.3 V, and adaptive runs allow 10 iterations. So every
step cut failed the same way. With 200 iterations the same step converges.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | One more attempt with 200 iterations at the smallest step, only after a failure that stopped the run before | runs that worked keep their bits; the limit of 10 stays the normal case |
| 2026-12-22 | The change is only in the general solver | the compiled solver hands every Newton failure to the general solver already |
| 2026-12-22 | `op_retry` of the operating point unchanged | the ticket asks for the run to finish; the warning `Operating point not found` stays |

## Checks

- C1: exit 0, 5021 rows to 100 us, `v(d)` 22.999997 to 22.999997 V.
- C2: `a_lost_current_source_is_noticed`: `v(d)` = 24 V is rejected by the same check.
- C3: exit 1, error line unchanged (`t=0 s, dt=9.54e-14 s`).
- Before the change the netlist of C1 stops with `Newton iteration failed ... (t=0 s, dt=9.54e-15 s)`.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-core` | 38 result lines, all ok; 0 failed (golden data included) |
| `cargo test -p lohuwika-cli --test newton_last_attempt` | 3 passed; 0 failed |
| `cargo clippy -p lohuwika-core -p lohuwika-cli --all-targets -- -D warnings` | no findings |
| full local run after the merge of `dev` (release, no LTO, without the 4 browser tests, which CI runs) | 1871 passed 0 failed 16 ignored |

## Test changes

None. New tests only.

## Related tickets, open points

- 170: `short_no_trip.cir` stopped before, both netlists of 170 now end with exit 0. Values not compared here.
- 223: K1 to K4 still stop (t about 3e-14 s), also with 200 iterations. Another cause; stays its own ticket.
- 160: unchanged, `maximum step count ... exceeded`. Out of scope.
