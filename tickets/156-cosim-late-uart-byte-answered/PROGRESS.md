# 156 - Progress

- State: done, waits for the full run and the merge

- Result: an endpoint with `checkpoint` keeps one right byte per UART frame, also when it answers at
  once. The answer time does not change the number of windows. Without `checkpoint` the notice for a
  changed frame also comes when the frame is bad or gone at the end.
- Version impact: Z

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | a late byte of the open window waits for the next window with `checkpoint` too | way named in the ticket; an answer to it then lies after its whole frame |
| 2026-12-22 | with `checkpoint` also a byte exactly at `t_acc` waits | an answer at once leaves no time between checkpoint and stop to take it back |
| 2026-12-22 | the notice for a bad or missing frame is decided at the end of the run | only then the final run is known; one place instead of one per window |
| 2026-12-22 | no such notice after a run that ended with an error | frames open at that time would give false notices |

## Tests

| Command | Result (summary line) |
|---|---|
| 4 new tests `t156_*` before the fix | 0 passed; 4 failed |
| `cargo test --release -p lohuwika-cli --test cosim` after it, with `t154_*` and `c17` | 69 passed; 0 failed; 2 ignored |
| `cargo test --release -p lohuwika-cosim` | 24 passed; 0 failed |

C1, C2: `t156_c1_c2_answer_to_a_late_byte`. C3: `t156_c3_byte_of_a_bad_frame`. C4:
`t156_c4_byte_of_a_frame_that_is_gone`. C5: `t154_*`, `c17`.

## Test changes

None. No expected time of a late byte changed.

## Open points

- Not tested with lohuwika-emu: it does not offer `checkpoint` yet.
