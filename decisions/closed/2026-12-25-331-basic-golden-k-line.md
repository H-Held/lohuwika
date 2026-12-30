# Golden stderr of `basic.cir` after K support

- Ticket: 331
- Asked: 2026-12-25, dennisclaude1
- Status: closed

## Question

LoHuWiKa#331 makes `K` lines run. The protected golden file `engine-golden/cli/basic.stderr`
(output of the C++ tool) still has the line
`basic.cir:25: error: k1: coupled inductors are not supported`. May this one line go away from the
expectation of `every_cli_golden_case_matches_byte_for_byte`?

## Why it matters

`crates/lohuwika-spice/tests/data/spice/basic.cir` line 25 is `K1 L1 L2 0.9` with two valid
inductors. With 331 the run of `basic.cir` prints the other 5 lines of the golden file unchanged
and exit code 1 as before, but not the K line. So the golden test fails, and 331 cannot merge.
Changing the netlist to keep the old output would be test manipulation.

## Options

| Option | Consequences |
|---|---|
| A: delete the line in `engine-golden/cli/basic.stderr` (trailer `Decision:`) | golden file shows the current wanted output; it no longer equals the C++ output of `759ab38` |
| B: golden file stays; `golden_stderr` in `cli_binary.rs` removes exactly this line for `basic`, like TC-001-1, and fails if the line is missing | golden file stays the C++ output; one more adapted line in test code (a new TC-331 entry) |
| C: no K support (drop 331 R1) | golden file and test stay; netlists with K keep running only in ngspice |

## Recommendation

B. The golden data stay the C++ reference, as `engine-golden/README.md` describes, and the
adaptation is visible in one place with TC-001-1.

## Blocked

The merge of 331. All code, tests and docs of 331 are done on `ticket/331-netlist-k-and-f-elements`.

## Can continue

All other tickets. 328 (saturation of coupled windings) does not need this.

## Answer

Henry, 2026-12-30 (chat with his AI): B. The golden file stays. The test removes exactly this line and fails if the line is missing.

Checked on 2026-12-30: with 331 only this line differs, exit code 1 as before.
