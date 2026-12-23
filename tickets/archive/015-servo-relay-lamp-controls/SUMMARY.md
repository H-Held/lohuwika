# 015 - Summary

- Result: library parts `generic_relay` and `generic_button_push` with the feature `bounce`.
  Docs: [relay-button.md](../../../docs/parts/relay-button.md).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/015-servo-relay-lamp-controls/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | `v_drop_out` below `v_pull_in` is a `[[limits]]` entry with constant bounds: E1472 before the run | E0202 cannot compare two parameters; an existing code, no change of the engine |
| 2026-12-23 | the machine looks at the level of the coil current, not at its edge | a relay with coil voltage in the operating point has no edge; it operates from time 0 on |
| 2026-12-23 | a bounce is a transition of the state to itself with its own time | `state` keeps the values 0 to 3 of the ticket |
| 2026-12-23 | times of the bounce: Lehmer generator (16807, 2^31 - 1), each interval 10 % to 100 % of `bounce_time / (2 * bounce_count)` | exact in `f64`, the same bits everywhere; always inside of `bounce_time` |
| 2026-12-23 | a coil or key that switches back during the bounce ends it | the ticket leaves it open |
| 2026-12-23 | `com` touches `no` and `nc` in turn while it bounces | R11 lets the contact toggle; one arm, no third position |
| 2026-12-23 | the columns `state` and `n_transitions` come from the state machine, not from `[[model.signals]]` | the engine writes them with the same names; a signal of that name is an error |
| 2026-12-23 | C15 with thresholds of 0.2 V and 0.1 V | the result file has 10 digits: 1 ns shows only at times below 1 s |
| 2026-12-23 | tests in `tests/relay_button.rs`, data in `tests/data/relay_button/`, not in `controls.rs` and `data/controls/` | 233 and 234 run at the same time; no merge conflicts |
| 2026-12-23 | new `tests/support/part_file.rs`; 235, 234 and 236 have the same file, byte for byte | the generated test of C3 is the same for all parts |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test relay_button` (all checks; C3 is `speed_medium`: 36 runs, median 3.3 s) | 22 passed; 0 failed |
| `lohuwika library-test library/` | 70 passed, 0 failed, 0 parts skipped, 0 parts without test |
| `lohuwika-libcheck check --deny-warnings library/` | 46 files: 0 errors, 0 warnings |
| `cargo test --release -p lohuwika-cli` for `library_parts`, `loads`, `stimulus`, `part_limits`, `state_machines`, `test_pairs`, `docs_commands` | 152 passed; 0 failed; 0 ignored |
| `cargo test --release -p lohuwika-libcheck -p lohuwika-libformat` with `skip_list_is_valid` | 320 passed; 0 failed; 2 ignored |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| full local run after the merge of `dev` | 2860 passed 0 failed 17 ignored (batch of 286 030 234 015 235) |

## Test changes

None.

## Not verified, open points

- C18: the exact text is
  `library/parts/controls/generic_relay.toml:<line>:<col>: error[E1472]: generic_relay: limit 'v_drop_out_below_v_pull_in': min must not be above max`.
- C6 has the text `.probe: expected v(net) or i(name)`: `.probe` knows no `s(...)` at all (open point of 011).
- `i_contact`, `p_contact` and `contact_overload` are those of `com` to `no`, as the ticket says. The current of `nc` is
  the column `i_nc`.
- Two instances with the same `seed` bounce in step.
- C2 runs `library-test` with the id `servo_vendor_x`; it uses the same check as `lohuwika-libcheck`.
- The guard `skip_list_is_valid` needs no new line: parts below `library/parts` are only in the cases `library .`,
  which it already leaves out.
- `library_parts.rs` lists the folders `parts`, `parts/loads` and `parts/noise` by name in
  `parts_by_kind`. The new folder `parts/controls` is checked by `library_reference_tests` only. Not changed here.
- 234 adds the same line `parts/controls/*.toml` to `library/library.toml`.
- Not run here: `cargo deny check` (no new dependency), Windows (only by CI).
