# 284 - Summary

- Result: `layout kelvin --dc` gives 20.7537 % for the straight and the turned measuring part. Tap and length no longer depend on
  the pieces of a track that turns back on the shunt pad. `layout decoupling --save-config` changes no file when the call fails.
  Docs: [kelvin.md](../../../docs/layout/kelvin.md#limits-of-the-check).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/284-kelvin-sign-and-pieces/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | a tap belongs to its shunt pad; the order of the `[[dc_element]]` pads gives the sign | the place of the sense pad says nothing about the net |
| 2026-12-23 | the sense pads of a 4-terminal shunt still go to the nearest pad of the element | they have no other relation in the config |
| 2026-12-23 | `kelvin` joins the pieces of a straight track before it builds the graph and sorts them (`Graph::of_whole_tracks`) | whole and cut tracks then give the same graph, so no rule of the walk on the pad has to be right for cuts |
| 2026-12-23 | a cut stays where a pad or a crossing track would lose its connection; at most 20 pieces are looked at for another way | no connection found before gets lost; without the limit a net with 6000 pieces ran over 3 minutes |
| 2026-12-23 | pieces are joined when the cut is less than 2 nm beside the line | KiCad rounds places to 1 nm |
| 2026-12-23 | `loops` and `decoupling` keep `Graph::new` | not part of the ticket |
| 2026-12-23 | the config is written after the comparison; if the baseline cannot be written (E0708), the added text is taken away again | R3: no file changes. Only when the file is still exactly as written |
| 2026-12-23 | `config::append_decoupling` stays as a public function | no change of the crate API |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-layout -p lohuwika-route -- --skip speed_medium --skip speed_slow` | 291 passed; 5 failed: the 4 browser tests of `tests/field.rs`, and one new unit test with a wrong expected number of pieces |
| after the correction of that new test: `-p lohuwika-layout --lib --test kelvin --test kelvin_dc --test decoupling --test loops` | 51, 21, 18, 20 and 14 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --test layout_cli --test test_pairs` | 14 passed and 3 passed; 0 failed |
| same tests with `src/` as before the fix | `a_turned_measuring_part_has_the_same_error`, `a_cut_next_to_a_sharp_corner_does_not_move_the_tap` and `a_failed_call_does_not_save_the_config` fail; 92 of the 400 random boards differ |
| `random_cuts_do_not_change_the_answer` with 10 other seeds, 4000 boards | 0 differ |
| 400 random boards with whole tracks, old and new program | same answers, except one last digit of an area (22.1262, 22.1263 mm2) |
| made board, 6000 pieces on the net of the shunt, median of 5 on a loaded machine | before 3.1 s, now 1.7 s |
| clippy, whole workspace, and `cargo fmt --all --check` | clean |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2763 passed 0 failed 17 ignored (batch of 283 284 285) |

## Eval

- C1: passed, 20.7537 % twice, with the test and with the two boards of the review.
- C2: passed, 400 boards with one to four places on the pad, three cuts each.
- C3: passed, exit 2, E0704, no config file.

## Test changes

None.

## Not verified, open points

- Not run on Windows.
- The 4 browser tests of `tests/field.rs` cannot run here.
- A cut that must stay for a connection can still move a tap. No such case came up in the random boards; they have no branches on the pad.
- Arcs are not joined. A corner of less than 2 nm counts as straight.
- 278 moves `quoted` and `address`: these lines are not touched, but `config.rs` changes next to `quoted`.
