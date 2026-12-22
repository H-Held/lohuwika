# 068 - Layout: IPC-2221 trace width check from `layout dc` currents

- Status: in-progress
- Difficulty: medium (current per track from the cell field, one formula, findings)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/068-layout-ipc-check
- Merge into: dev
- Needs: none (036 done)
- Related: 035 (same IPC-2221 formula; one shared function), 037 (thermal), 069
- Decision: none
- Version impact: Y

## Goal

`layout dc` knows the real current in the copper. Compare each track with
the IPC-2221 minimum width as quick plausibility check, PASS/FAIL for CI.

## Requirements

- R1: `lohuwika layout dc ... --ipc-check [--delta-t <K>]` (default ΔT 10 K):
  per track segment current = flux of the cell current across the segment
  centre line; required width from IPC-2221: I = k · ΔT^0.44 · A^0.725
  (A in mil², k = 0.048 outer layer, 0.024 inner layer), copper thickness
  from the board stack-up.
- R2: Finding `ipc2221_width` per segment with `actual_mm < required_mm`:
  message `track <net> <layer> at (<x>, <y>): <I> A needs <req> mm (IPC-2221, ΔT <dT> K), has <act> mm`.
- R3: JSON field `ipc_check`: list `{net, layer, x_mm, y_mm, current_a, required_mm, actual_mm, ok}`.
- R4: `--ipc-check --strict`: exit 3 if any finding; without `--strict`
  findings do not change the exit code (as layout rule: findings are not errors).
- R5: The formula lives in one function used by 035 and 069.
- R6: Docs in `docs/api/layout.md`: method, formula, source, limits (IPC-2221 is conservative, single straight track, no planes).

## Edge cases and errors

- Stack-up without copper thickness: assume 35 µm, warning `no copper thickness in stack-up: 35 µm assumed`.
- `--delta-t` ≤ 0 or > 100: `error E0960: --delta-t must be in (0, 100] K`, exit 2.
- `--strict` without `--ipc-check`: usage error exit 2 `--strict needs --ipc-check`.

## Affected areas

- `crates/lohuwika-layout/` (current per segment, check), `crates/lohuwika-cli/src/layout_cmd.rs`, `docs/api/layout.md`, `CHANGELOG.md`.

## Out of scope

- IPC-2152: its charts are in the paid standard; licence unclear. Separate ticket after Henry's decision.

## Decisions and assumptions

- 2026-12-09: Only IPC-2221 (public formula). IPC-2152 later, after licence check (assumed).
- 2026-12-09: Error code E0960 in layout range (assumed; check free number at build time).
