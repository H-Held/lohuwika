# 287 - Progress

Updated: 2026-12-23 06:45 UTC

## State

Code, tests and docs are done. Nothing is committed yet.

## Next step

Full run, review, merge by the coordinator.

## Decisions and assumptions

- 2026-12-23: the windings are the two elements of type `L` in `[model]`; the first node is the dotted end; no new key. Why: the format stays as it is, the shipped part needs no change.
- 2026-12-23: a `coupled` part without exactly two `L` elements is refused with E1371, its title is now "invalid coupling factor or windings". Why: R3. A new code needs a fixture in `library/tests`, where the skip list is at its limit, and changes of 3 tests with a fixed number of codes.
- 2026-12-23: a winding that is switched off by its `feature` gives a warning, no error. Why: such a part loads today (R2), but the coupling must not vanish silently (R3).
- 2026-12-23: new `Circuit::couple(l1, l2, k)` for inductors that exist; `coupled_inductors` uses it. Why: the device order of a part stays, so its other results stay.
- 2026-12-23: second reference test in the part: open winding 2 has -0.6 V. Why: `library-test` finds a lost coupling; the old test is unchanged.

## Ideas

None.

## Rejected approaches

- A new key that names the windings: the shipped part would need it, and two `L` elements are clear without it.
- A new error code E1373: see the second decision.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test coupled_inductor` (C1, C2, C3, `.op`, `.dc`, `.step`, `--mc`) | 8 passed; 0 failed |
| `cargo test --release -p lohuwika-libcheck --test cli` (C3: `coupling_without_two_inductors_is_e1371`) | passed, part of the next row |
| fast tests of core, spice, libformat, libcheck, cli | 2327 passed; 1 failed: a wrong run number in the new test `steps_and_tolerance_runs_see_the_coupling`; fixed, then 8 passed |
| `lohuwika-libcheck check --deny-warnings library/` (C4) | 44 files: 0 errors, 0 warnings |
| `lohuwika library-test library`, before and after (C4) | 65 and 66 passed; the only new line is the new test of this part |
| the program without the fix with the new reference test | fails, as wanted: `V(p2): got 0, expected -0.6` |
| clippy, whole workspace; `cargo fmt --check` | clean |

## Test changes

None.

## Open problems

- `docs/TASKS.md` has no task for this ticket.
- `.ac` was not tested: 065 is not on `dev`. It has to read `Circuit::couplings`.
- `eval.md` C4 names `lohuwika-libcheck validate`; the command is `check`.
- Windows, the comparison with the C++ programs and the slow and medium
  tests were not run here.
- `Circuit::set_value` keeps the mutual inductance, as documented. No netlist reaches this: windings of a
  part get new values only with a new import.
- `Circuit::describe_json` does not show couplings, as before.
