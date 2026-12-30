# 113 - Live analysis while placing: layout checks and Monte Carlo rerun on every board change

- Status: in-progress
- Difficulty: expert (incremental reruns within a time budget, cancelling stale runs, two event sources)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/113-live-placement-analysis
- Merge into: dev
- Needs: 112 (live stream format on `dev`), 034 (decoupling check), 035 (crossings check), 085 (kelvin check)
- Related: eda#004 (live editor events), eda#007 (panel), studio#022, 034, 035, 085, 101 (layout checks), 049 (layout parasitics)
- Decision: none
- Version impact: Y

## Goal

While Henry places parts in KiCad, LoHuWiKa shall show at once what the move
does: decoupling distances, Mikado crossings, Kelvin taps, and the Monte
Carlo yield of the circuit with layout-dependent values.

## Requirements

- R1: `lohuwika live <board.kicad_pcb> [--netlist <file>] [--checks <list>] [--mc <n>] --live <target>`
  watches the board. Event sources: eda#004 event channel when available,
  else file save (`.kicad_pcb` modification, debounce 300 ms).
- R2: On each change: rerun the chosen layout checks (default: those
  configured in the project: decoupling, crossings, kelvin, stray) and send
  one `{"kind":"layout","check":<name>,"summary":{...},"changed":[...]}` line
  per check within 1 s for a board of 200 parts.
- R3: With `--netlist` and `--mc`: after the layout checks, rerun the Monte
  Carlo with values that depend on the layout (trace resistance from
  `layout dc`, loop inductance from 033 where configured as `[[live.param]]
  element, source`); stream as in 112.
- R4: A new change cancels the running analysis of the previous state within
  200 ms; results of a cancelled state are never sent.
- R5: Each line carries `board_rev` (counter of the change), so views show
  only the newest state.

## Edge cases and errors

- Board file temporarily unreadable while KiCad writes it: retry 3 times at 100 ms, then line `{"kind":"error","code":"E1420","text":"cannot read board after save"}`, watching continues.
- Unknown check name: exit 2, `error E1421: unknown live check '<name>'`.
- `[[live.param]]` names an element not in the netlist: exit 1, `error E1422: live param element '<el>' not in netlist`.

## Affected areas

- `crates/lohuwika-cli` subcommand `live`, `crates/lohuwika-layout` (incremental entry points), `docs/api/live.md`, `CHANGELOG.md`.

## Out of scope

- Views (studio#022, eda#007). Changing the board.

## Decisions and assumptions

- 2026-12-11: Henry: "Monte Carlo live view beim Platzieren und beim Simulieren" read as: live layout checks plus Monte Carlo with layout-dependent values, rerun on every placement change (assumed).
- 2026-12-11: File-save fallback so this works without the fork (assumed).
- 2026-12-11: E1420 to E1429 reserved (assumed).
- 2026-12-21: moves 100 ms apart are merged by the 300 ms debounce, so no cancel is tested; C6 uses 500 ms. C1 needs the checks of 034, 035 and 085, added to `Needs`.
