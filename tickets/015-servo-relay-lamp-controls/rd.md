# 015 - Relay and push button with contact bounce

- Status: in-progress
- Difficulty: hard (state machines with 1 ns edges, seeded bounce)
- Task: LIB-05
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/015-servo-relay-lamp-controls
- Merge into: dev
- Needs: 229: state machines on `dev`; LoHuWiKa#012: drives and measurement files on `dev`
- Related: LoHuWiKa#013 (fits these parts), LoHuWiKa#014 (motors)
- Decision: none
- Version impact: Y

## Goal

Relay and push button, both with contact bounce, as customisable generic parts
that can model real devices and be compared with measurements. Servo: 233.
LED, strip, lamp, potentiometer: 234. All states,
currents and powers are probes; user inputs (button) are drives (LoHuWiKa#012).

## Requirements

Common to all parts:

- R1: Part ids: `generic_relay`, `generic_button_push`; 233: `generic_servo_hobby`;
  234: `generic_led`, `generic_led_strip` (both exist, extended),
  `generic_lamp_incandescent`, `generic_potentiometer`. No vendor model, no copied
  datasheet data; `quality = "draft"`, `kind = "estimate"` or `"textbook"`.
  `lohuwika-libcheck check --deny-warnings library/` passes. Description lists
  what is not modelled.
- R2: Every constant is a `[[parameters]]` entry with unit, `default`, `min`,
  `max` where sensible, all adjustable. Existing reference tests of LED and
  strip pass unchanged.
- R3: Probes are `[[model.signals]]` (columns `s(<instance>.<name>)`, exact
  names below). Power into the part is positive.

`generic_relay`: pins `coil_p`, `coil_n`, `com`, `no`, `nc`.

- R9: Parameters: `r_coil` (Ohm), `l_coil` (H), `v_pull_in` (V), `v_drop_out` (V),
  `t_operate` (ms), `t_release` (ms), `r_on` (20 mOhm), `r_off` (1 GOhm),
  `i_contact_max` (A), `bounce_time`, `bounce_count`, `seed` (feature `bounce`).
  `v_drop_out` < `v_pull_in` (else E0202 by the part's own range rule, see edge cases).
- R10: Pull-in when coil current `>= v_pull_in / r_coil`; drop-out when it falls
  to `<= v_drop_out / r_coil`. After pull-in the contacts switch after
  `t_operate`; after drop-out after `t_release` (within 1 ns, LoHuWiKa#011). Coil is
  `r_coil` + `l_coil` in series, always (armature position effect not modelled).
- R11: `+bounce`: after each contact switch the contact toggles
  `2 * bounce_count` more times inside `bounce_time` (intervals from `seed`),
  ends in the new state. Same seed same pattern.
- R12: Signals: `coil_current`, `coil_voltage`, `p_coil`, `state` (0 released, 1
  operating, 2 operated, 3 releasing), `contact_closed` (`com`-`no`), `i_contact`,
  `v_contact`, `p_contact`, `contact_overload` (1 while `|i_contact| > i_contact_max`).

`generic_button_push`: pins `a`, `b`.

- R17: Drive `pressed` (0..1, default 0). Closes at `pressed >= 0.6`, opens at
  `<= 0.4`. Parameters `r_on` (20 mOhm), `r_off` (1 GOhm), `normally_closed`
  (boolean, default false), feature `bounce` (`bounce_time` 1 ms, `bounce_count`
  3, `seed`): as R11. Signals `contact_closed`, `i_contact`, `v_contact`, `p_contact`,
  `n_transitions` (count since start).

## Edge cases and errors

No new codes; engine codes of LoHuWiKa#010-012 (E0202, E0203, E0267, W0260).

- Relay `v_drop_out >= v_pull_in` on an instance: E0202 (the part declares
  `v_drop_out` `max` through an expression-free default and the instance check is done by an
  `assert`-style signal; if not expressible, a library-test negative with the exact text is
  enough: record the choice in `PROGRESS.md`).
- Button `pressed` stuck between 0.4 and 0.6: state unchanged (hysteresis).
- Relay coil unpowered at start: released, contacts per `nc`.

## Affected areas

- `library/parts/loads/` or new `library/parts/actuators/`, `library/parts/controls/`: new part files
  (one per part), CSV data if needed.
- `library/docs/CATALOG_PLAN.md`: add relay (replaces `generic_relay_coil`), button.
- `CHANGELOG.md`, `docs/TASKS.md` row LIB-05.

## Out of scope

- Servo (233), LED, strip, lamp, potentiometer (234), solenoid, heater, pump.

## Decisions and assumptions

- 2026-12-21: split (Henry: his AI decides which tickets to split). Servo: 233. LED, strip, lamp, potentiometer: 234. Reason: only relay, button and servo need state machines.
- 2026-12-03: relay id `generic_relay` (coil plus contacts) instead of `generic_relay_coil` of CATALOG_PLAN (assumed).
