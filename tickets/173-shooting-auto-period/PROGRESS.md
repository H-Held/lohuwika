# 173 - Progress

Updated: 2026-12-23 08:00 UTC

## State

Done: code, tests, docs, changelog, test pairs, task. One test of LoHuWiKa#030 has to change, see "Test changes".

## Next step

Decide the test change. Then merge after LoHuWiKa#200: both change `shooting.rs`, `shoot_cmd.rs` and `lib.rs`.

## Decisions and assumptions

- 2026-12-23: the search is `Circuit::find_period` in `transient/shooting/auto.rs`, on the general solver in normal
  mode. The compiled solver has no state to go on from.
- 2026-12-23: a period of a `pulse` or `sin` source counts when 1 to 100 of them are within 1e-3 of the detected
  period; the longest one wins. With more than 100 a wrong whole number would fit by chance.
- 2026-12-23: new code E0368: the watched signal must move at least half as much in the solution as in the search. A
  constant solution repeats with every period.
- 2026-12-23: a notice when the solution already repeats after a part of the period.
- 2026-12-23: a warning beside the error when no source has the detected period.
- 2026-12-23: the CSV comment keeps `, iterations=<n>` at its end, after `(auto, probe <probe>)`.
- 2026-12-23: E0361 is `<netlist>: error[E0361]: ...`, exit 1. E0320 keeps its form of LoHuWiKa#018
  (`lohuwika: error E0320: ...`); C7 writes `error[E0320]`.
- 2026-12-23: `--steady auto` works too. `--steady-stop` changes nothing with `--shoot auto`; `--steady-extra-cycles` makes
  the search longer. The `steady:` line is not printed.
- 2026-12-23: `--shoot <number>` with `--steady` stays a usage error.

## Rejected approaches

- Detection on the compiled solver: faster, but switches, gate drivers and junction charges are not in its rows.
- The period as an extra unknown for free-running circuits: another algorithm, out of scope.

## Tests

See the table in the summary.

## Test changes

Was needed, done below as TC-173-1: `shoot030_c03_auto_is_a_usage_error` in `crates/lohuwika-cli/tests/shooting.rs` expects exit 2 and
`option --shoot needs a period in seconds` for `--shoot auto` alone. This ticket asks for exit 1 and E0361.

## Open problems

- LoHuWiKa#030: with `--shoot <period>` the first row (t = 0) can have a wrong current of a voltage source.
  `steady/pwm_rc.cir`, `--shoot 5e-5`: `i(vp)` 1.86e-4 A, right is 9.13e-4 A. States and the later rows are right.

## Test changes

TC-173-1 done 2026-12-23: [docs/TEST_CHANGES.md](../../docs/TEST_CHANGES.md).
