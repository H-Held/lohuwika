# 355 - Progress

Updated: 2026-12-30 UTC

## State

New tests for every path of the list, or a reason (below). No test showed a bug. No existing test changed.

| List | Test or reason |
|---|---|
| 067 `doubts` | `cli/pz_cmd` unit tests (all four messages, certain list); two rows added to `docs/api/pole-zero.md` |
| 031 `--fixed-step`, shooting | `cli/period_cache::fixed_steps_and_shooting_have_no_cache` |
| 031 "no source has the detected period" | `cli/period_cache::a_repeated_pwl_has_no_period` |
| 031 "a period could not be simulated from its start" | reason: the compiled solver, which alone has the cache, refuses circuits with a memory (delay, state machine, monitor) before. Left is a solver failure in a period that the run itself just solved |
| 031 `MOST_DROPS` | reason: named in the ticket as hard to reach; needs 5 wrong entries of a circuit that counts as steady |
| 081 "not eligible", matrix exponential | `core/linexact`: `every_kind_of_element_names_its_reason`, `the_number_of_unknowns_has_a_limit`, `a_step_without_a_matrix_exponential_is_an_error`. The arm `Kind::I` "pin or load drivers" cannot be reached: a driver always is in `drivers`, checked first. MOSFET, bipolar and LED have a name in the same `match` as the tested ones; the first two have charges only on demand, no own path |
| 216 BDF2, shooting | `cli/charge::bdf2_and_shooting_take_the_charge` |
| 222 `n` without `bv` | `cli/diode_nbv::n_without_bv_has_no_breakdown` |
| 240 no free place | `cli/route_cli::a_via_without_a_free_place_stays` (exit code 3, via back at its place) |
| 242 warnings | `cli/import_kicad::warnings_of_an_unfinished_schematic`; W1490 has tests since 242 (`c8_...`, `c9_...`) |
| 242-6 doc of `Imported.nets` | the text said "sorted by name", the code never sorted: text corrected, no behaviour change |
| 242-5 unit per instance | reason: needs a reference netlist of a real KiCad with one sheet used twice and other units. No KiCad on this computer. Open point |
| 318 NaN in `.dc`, curve range | `cli/dc_cmd` unit test; `cli/loads::a_curve_with_an_input_that_is_not_a_number`: a run cannot get there, the solver refuses NaN first |
| 318-3 NaN and infinite | `cli/part_limits::an_infinite_value_and_none_give_one_line` |
| 319 last sweep point | `spice/parts::bench::check_and_engine_have_the_same_last_point` |
| E0902 | reason: defensive, named in the ticket |

## Next step

Full run and CI in one batch with 356, then merge.
