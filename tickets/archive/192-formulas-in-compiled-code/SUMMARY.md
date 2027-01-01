# 192 - Summary

- Result: done with R1 to R4. R4 has no limit for `timer_l1`, 333 is dropped
  ([decision](../../../decisions/closed/2026-12-26-192-timer-l1-speed.md), Henry, 2026-12-30).
- Version impact: Y (new public API in `lohuwika-core`, new `--timing` key `interpreted`).
- Last complete progress: commit `805dd220`, `tickets/192-formulas-in-compiled-code/PROGRESS.md`.

## What changed

- R2: `lohuwika_core::expr`: `Tape`, `OpCode`, `Instr`, `ControlKind`, `ControlRef`,
  `TapeCurve`, `TAPE_MAX_*`, `evaluate`, `ExprScalar`, `value`, `gradient`, `wide_gradient`,
  new `Tape::check`, `OpCode::stack`. Compiler stays in `lohuwika-spice`, which re-exports the
  names. `Circuit::behavioural_current_tape` / `behavioural_voltage_tape`; closure API stays.
  Spice B/E/G sources and part sources use the tape API.
- R1: `compiled/formula.rs`: formulas with the same code form a group; every operation runs for
  all lanes at once, value and derivatives as `evaluate::<Dual<K>>` does, same order.
- R3: per-formula interpreter with reason in `SimResult::interpreted` and `--timing`
  `interpreted` ([timing.md](../../../docs/api/timing.md#formulas)). Env
  `LOHUWIKA_FORMULAS=interpreter` for tests.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-26 | Loops in Rust, not machine code | R1 allows both; calls into `lohuwika-math` keep the same bits on every system without a second encoder |
| 2026-12-26 | All opcodes except curves in the loops, not only the R1 list | `filt_l3` and `timer_l1` use `tanh`, `sin`; each opcode has the same-bit test |
| 2026-12-26 | No AVX2 version of the formula loops | calls into `lohuwika-math` from AVX2 code: 909 against 732 ns per group of 12 `timer_l1` comparators |
| 2026-12-26 | R3/C5: an interpreted formula keeps the run on the compiled solver; new key `interpreted`, not `fallback` | `fallback` means "general solver did the run" (fast mode, period cache read it); a whole-run fallback would be slower than `dev`. C5 checks key, CSV of the interpreter, 163 R3 of the general solver |
| 2026-12-26 | R4 `timer_l1` as a question to Henry (closed 2026-12-30: no limit) | its formulas were about 19 % of `solve_s` (instrumented run: 386 to 468 ms of 2.05 to 2.43 s): at most 1.23 times |

| 2026-12-30 | Merge with 221, 358, 359: Henry's prototype `LOHUWIKA_STEP=code` in `compiled/` unchanged, both switches documented in `compiled/mod.rs` | his code stays as it is |
| 2026-12-30 | `reduce.rs` copies the tape of a formula into the merged circuit; new test `core/formula_tape::formulas_stay_in_the_loops_after_a_merge_of_elements` | without it `.options reduce=1` (358) would lose the loops |

## Rejected approaches

- Machine code for formulas; whole-run fallback for other functions (see decisions).

## R4 measurement

`scripts/bench/suite50/netlists`, `lohuwika run --threads 1 --timing --record none`, release,
7 alternating runs, dev `bf16953a` against the ticket, machine shared with other agents (load 8 to 11):

| Circuit | dev `solve_s` median | 192 | Times |
|---|---|---|---|
| `filt_l3_sk_spectrum36` | 3.659 s | 2.618 s | 1.40 (CPU time 1.41) |
| `timer_l1_monostable_ring` | 2.483 s | 2.392 s | 1.04 (CPU time 1.08; other runs 1.02 to 1.18) |

## Checks of eval.md

| # | Result |
|---|---|
| C1 | `cli/formula_loops::suite_circuits_give_the_csv_of_the_interpreter` (shortened copies), and the full suite50 circuits: dev and 192 binary SHA-256 equal (`c3718c27...`, `725e516c...`) |
| C2 | `cli/formula_loops::edge_values_give_what_the_interpreter_gives`: same CSV and error text; unit test with 13 edge values per opcode |
| C3 | temporary copy, `tanh` slope `1 - t t` as `(1 - t)(1 + t)`: C1 fails (`filt_l3.cir: the CSV differs`); Div `(d - q d') inv` as `d inv - q d' inv`: unit test fails |
| C4 | `core/formula_tape::tape_and_closure_give_the_same_bits` |
| C5 | `cli/formula_loops::a_formula_outside_the_loops_is_named_in_timing`, `core/formula_tape::a_curve_stays_in_the_interpreter_with_its_reason` |
| C6 | `filt_l3` 1.40 times; `timer_l1` has no limit |

Also `core/formula_tape::tape_formulas_are_within_the_limit_of_the_general_solver` (163 R3)
and `core/formula_tape::a_wrong_tape_is_refused_and_adds_nothing`.

## Tests

| Command | Result |
|---|---|
| `cargo test --workspace --release --locked --no-fail-fast -j 4` (flock), state merged into dev (dev with 024 merged) | 4306 passed, 4 failed (browser tests of `lohuwika-layout --test field`, no Chromium on this machine, pass in CI), 26 ignored (`805dd220`) |
| CI 52794283884 of `805dd220` | Linux, Windows, cargo deny: success |
| same, earlier states (before 216; with 216, 021, 081; with 049, 335, 242 at `ea687449`) | 3557 / 3578 / 3662 / 3686 / 3797 passed, always the same 4 failed |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | clean |

## Test changes

None.

## Open points

- Henry measured on 2026-12-30 (12 alternating pairs, before the merge of 358 and 359): `timer_l1` 1.08 times, `filt_l3` 1.47 times.
- The speed was not measured again after the merge of 358 and 359.
- macOS is not checked in this CI. Windows only in CI. The loops use no system-specific code.
