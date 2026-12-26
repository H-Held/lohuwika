# 192 - Summary

- Result: done with R1 to R3 and R4 for `filt_l3`. R4 for `timer_l1` moved to 333 with an
  open [decision](../../../decisions/open/2026-12-26-192-timer-l1-speed.md).
- Version impact: Y (new public API in `lohuwika-core`, new `--timing` key `interpreted`).
- Last complete progress: commit `69234d9b`, `tickets/192-formulas-in-compiled-code/PROGRESS.md`.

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
| 2026-12-26 | R4 `timer_l1` moved to 333, decision for Henry | its formulas were about 19 % of `solve_s` (instrumented run: 386 to 468 ms of 2.05 to 2.43 s): at most 1.23 times |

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
| C6 | `filt_l3` 1.40 times; `timer_l1` see 333 |

Also `core/formula_tape::tape_formulas_are_within_the_limit_of_the_general_solver` (163 R3)
and `core/formula_tape::a_wrong_tape_is_refused_and_adds_nothing`.

## Tests

| Command | Result |
|---|---|
| `cargo test --workspace --release --locked --no-fail-fast` (flock), before the merge of 216 | 3557 passed, 4 failed, 20 ignored: the 4 failed are `lohuwika-layout --test field` browser tests (no headless Chromium; known, accepted by Dennis) |
| same on `a4ccf686` (dev with 216 merged, archive done) | 3578 passed, 4 failed (the same 4 `field` browser tests), 20 ignored |
| same on `cafbfbb0` (dev with 021 merged) | 3662 passed, 4 failed (the same 4 `field` browser tests), 21 ignored |
| same on `333c88d4` (dev with 081 merged), the state merged into dev | 3686 passed, 4 failed (the same 4 `field` browser tests), 21 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | clean |

## Test changes

None.

## Open points

- 333 / decision: `timer_l1` speed limit.
- Not verified: Windows and macOS (CI). The loops use no system-specific code.
