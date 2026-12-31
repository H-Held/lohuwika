# 074 - Live session: change values while the simulation runs

- Status: in-progress
- Difficulty: expert (engine state across parameter changes, versioned RPC, concurrency with Studio)
- Task: INT-14 (part: JSON-RPC session), ENG-11 user
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/074-live-session
- Merge into: dev
- Needs: none (029 done: `advance_to`, snapshot, restore on `dev`)
- Related: studio#012 (live edit UI), 020 (API version), 057
- Decision: none
- Version impact: Y

## Goal

Turn a potentiometer while the circuit runs and see the effect at once.
Studio drives one LoHuWiKa process by JSON-RPC over stdin/stdout.

## Requirements

- R1: `lohuwika session`: JSON-RPC 2.0, one message per line on stdin/stdout,
  `api` version from 020 in the `hello` reply.
- R2: Methods: `load {netlist}`, `advance {until}`, `set_param {element, key, value}`,
  `get {signals, from, to}`, `snapshot`, `restore {id}`, `stop`.
- R3: `set_param` takes effect at the current time; capacitors and inductors
  keep their state (voltage, current). Reply names the time it applied.
- R4: `advance` streams `progress` notifications at most every 100 ms.
- R5: Docs `docs/api/session.md` with every method, error and an example
  transcript.

## Edge cases and errors

- Method before `load`: JSON-RPC error `-32001`, message `E1110: no netlist loaded`.
- Unknown element or key: `-32002`, `E1111: unknown parameter <element>.<key>`.
- Value out of range (≤ 0 for R, C, L): `-32003`, `E1112: <element>.<key> must be > 0`; state unchanged.
- stdin closed: process ends within 1 s, exit 0.
- `restore` with unknown id: `-32004`, `E1113: unknown snapshot <id>`.

## Affected areas

- `crates/lohuwika-cli/` (`session`), `crates/lohuwika-core/` (parameter change in running state), `docs/api/session.md`, `CHANGELOG.md`.

## Out of scope

- Network transport (later JSON-RPC over TCP). Studio UI (studio#012).

## Decisions and assumptions

- 2026-12-09: stdin/stdout transport, matches "Studio runs LoHuWiKa as own process" (Henry, 2026-12-03) (assumed).
- 2026-12-09: Error range E1110–E1119 (assumed).
