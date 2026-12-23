# 013 - Progress

Updated: 2026-12-23 08:55 UTC

## State

Done: `lohuwika fit <netlist>`, docs, tests. Not committed; the coordinator reviews and merges.

- `crates/lohuwika-math/src/levenberg.rs`: bounded Levenberg-Marquardt, standard errors, identifiability.
- `crates/lohuwika-cli/src/fit_cmd/parameters/`: command, simulation as a function of the parameters, report.
- `crates/lohuwika-spice/src/parts/instance.rs`: `PartLibrary::parameter`, `PartLibrary::set_parameter`.
- Docs: `docs/api/fit-parameters.md`.

## Next step

Full run after the merge of `dev`, then the archive.

## Decisions and assumptions

All 2026-12-23.

- `fit rational` (079) stays as it is. Arguments with `--library`, `--measurement`, `--param` or `--target`, or a first
  argument that is a file, mean the new fit. So `fit` and `fit poly` keep their messages.
- `W0290` is printed as `warning: W0290 ...` like `W0260`; a `notice:` line behind it names the reason.
- `error[E0297]: simulation ...` has a colon like all codes. `eval.md` C20 has none; seen as a typing error.
- The condition number is taken after the columns of `J` have size 1. Else it would depend on the units (`k_e` against
  `inertia`). A parameter without influence is found by the size of its column.
- Beyond R5 also W0290: two parameters that differ by less than the error of the finite differences, and a standard error
  above a factor of e. Else such a value would look good.
- `std_err` is `null` where the data do not give the value (at a bound, dependent, no influence).
- New codes: E0300 (measurement outside of the simulated time), E0301 (unit), W0291 (`step_too_small`).
- User bounds wider than the part allows are cut, with a notice.
- `--write-params` is not written without convergence. The TOML is not read by `run` yet; the docs say so.
- Explain texts are in `docs/api/fit-parameters.md`, as for 012: a guard fixes the list of `lohuwika-libcheck explain`.
- `--weight` is a factor of the squared residual.
- `.step` in the netlist is refused. Runs for the derivatives go in parallel on the allowed cores; own small loop, because
  the runs of `.step` are tied to CSV output and progress lines.
- `.tran` of the test netlists has 500 us steps, so a fit takes below 1 s.

## Ideas

- Read the `[[instances]]` file in `run`. Several starts. Fit of R, L and C.

## Rejected approaches

- Fixed time steps for smoother derivatives: not needed, and the result would not be that of `lohuwika run`.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test fit` (C1 to C22, closed solution of the motor, standard error, weights, 16 old tests) | 45 passed; 0 failed |
| `cargo test --release -p lohuwika-math -p lohuwika-spice` without speed tests | 360 passed; 0 failed |
| `cargo test --release -p lohuwika-cli` with `--lib --bins` and `test_pairs`, `cli`, `cli_binary`, `usage_errors`, `docs_commands`, `library_parts`, `stimulus`, `motors`, `version`, `measure`, `step` | 279 passed; 0 failed |
| C19: 3 parameters, 2 targets, 200 points, release build, machine under load | 0.57 s, median of 5 runs (limit 60 s) |
| clippy, whole workspace | clean |

## Test changes

None.

## Open problems

- Not run here: `cargo deny` (no new dependency), Windows.
- W0260 of a drive outside of its limits is not shown by `fit`; `lohuwika run` shows it.
