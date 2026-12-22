# 093 - Action: report name of a netlist without extension in a dotted directory

- Status: in-progress
- Difficulty: easy (one shell function, self-test)
- Task: none
- Requested by: Henry (standing order, WORKFLOW.md "Cleanup ticket": bug found by 092)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/093-action-report-name
- Merge into: dev
- Needs: none
- Related: 092 (finding S1), 056
- Decision: none
- Version impact: Z

## Goal

`scripts/ci-action.sh` names the reports of a netlist `basename "${n%.*}"`.
The extension is cut from the whole path, not from the file name: netlist
`tests/a.b/net` (no extension) gets reports `a.csv`, `a.xml`, `a.json`.
Two such netlists in `a.b/` collide with a wrong message
(`two netlists named 'a'`).

## Requirements

- R1: Report name = file name of the netlist without its last extension.
  `tests/a.b/net` -> `net`; `x/rc.cir` -> `rc`; `x/rc.v2.cir` -> `rc.v2`.
- R2: A file name without extension stays whole. A file name starting with
  a dot and no other dot (`.cir`) stays whole (assumed).
- R3: The duplicate-name check uses the same name.

## Edge cases and errors

- Name with spaces: not supported by the glob input (documented in
  `action.yml`), no change.

## Affected areas

- `scripts/ci-action.sh` (`report_name`), `examples/ci/selftest.sh`,
  `docs/ci.md` if it names the rule.

## Out of scope

- Other inputs of the action, report formats.

## Decisions and assumptions

- 2026-12-11: found by review in 092, checked in bash
  (`basename "${n%.*}"` with `n=tests/a.b/net` gives `a`).
