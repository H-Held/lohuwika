# 025 - Summary

- Result: `lohuwika-mcp` has five simulation tools: `sim_run`, `sim_status`, `sim_read_waveform`, `sim_stop`, `sim_run_tests`.
- Merged into: dev. Version impact: Y.
- Last complete progress: commit `2a3ab14f`.

## What changed

- `crates/lohuwika-mcp/src/sim.rs`: imports the open KiCad project into a private temporary folder, runs `lohuwika` there. KiCad
  files are only read. Docs: [mcp.md](../../../docs/api/mcp.md), section "Simulation tools".
- `lohuwika test`: `--filter`, `--netlist`, `failure.limit` in test report 1.2 ([test.md](../../../docs/api/test.md)).

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-26 | a tool waits at most 60 s; `running` at once when the estimate of LoHuWiKa is above that | R5; short runs need no polling |
| 2026-12-26 | all `sim_*` tools need level `simulate` | one level for the whole group |
| 2026-12-26 | fresh netlist through `--netlist`, not into the project folder | no file of the user is changed |
| 2026-12-30 | takeover of the lock on Dennis's explicit order, pushed work kept | the session of the old lock had ended |
| 2026-12-30 | a run that cannot start leaves the list; a stop before the start works; `analysis` takes `hb` | found in the review; the first stayed `running` for ever |

## Tests

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `2a3ab14f` (Linux, local) | 4415 passed; 4 failed (browser tests of `lohuwika-layout --test field`, no Chromium on this machine, run in CI); 25 ignored |
| CI [52854573062](https://github.com/H-Held/lohuwika/actions/runs/52854573062) at `2a3ab14f` | Linux, Windows, cargo deny: success |

Every check C1 to C15 has a test (`mcp/sim_tools`, `mcp/sim_kicad`, `cli/test_cmd::t025_*`). They use the real `lohuwika` and a fake
KiCad; no check asks for a real one.

A full run at `35b1b736` failed in `c8_c9_c10_long_run_running_percent_and_stop`: the long run of the test took 50 s, C10 asks for more
than 60 s. The run of the test is ten times as long now. The next one, at `959acf2a`, failed in `r5_run_longer_than_the_wait_is_polled`
for the same reason: run 0.29 s, wait 0.3 s; the wait is 20 ms now. Expected values unchanged. Both tests are new in this ticket.

## Test changes

- TC-025-1: test report version 1.2 and key `limit` in `c14_json_report`, `c18_exit_codes`, `c1_c2_doc`.
- TC-025-2: simulation tools in the tool list of `c1_initialize_and_tools_list`.

## Open points

- Not run against a real KiCad: LoHuWiKa#334.
- `lohuwika::run_tests::speed_medium::a_pipe_kept_open_by_a_grandchild_ends_at_the_limit` (021) failed once in 8 runs on 2026-12-26, not
  since.
