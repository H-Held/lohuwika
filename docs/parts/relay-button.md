# Relay and push button

Contacts with exact switching times and an optional bounce (LoHuWiKa#015). Part files:
[generic_relay.toml](../../library/parts/controls/generic_relay.toml),
[generic_button_push.toml](../../library/parts/controls/generic_button_push.toml).

```spice
* A bouncing button switches a relay
V1 vcc 0 12
X1 vcc coil generic_button_push +bounce seed=7
.stim X1 pressed steps 0:0 5m:1 60m:0
X2 coil 0 vcc lamp nc generic_relay +bounce
R1 lamp 0 24
R2 nc 0 10k
R3 coil 0 10k
.tran 100u 100m 0 100u
```

## `generic_relay`

Pins `coil_p`, `coil_n`, `com`, `no`, `nc`. The coil is `r_coil` (360 Ohm) and `l_coil` (0.5 H) in series.

- Pull-in when the coil current reaches `v_pull_in / r_coil` (8 V), drop-out when it falls to `v_drop_out / r_coil`
  (2 V). `v_drop_out` must be below `v_pull_in`, else the run stops with E1472.
- The contact switches `t_operate` (7 ms) after the pull-in and `t_release` (3 ms) after the drop-out. Both times are
  exact, whatever the largest step.
- `r_on` (20 mOhm), `r_off` (1 GOhm), `i_contact_max` (10 A).
- A relay that has its coil voltage in the operating point is released there and operates from time 0 on.
- A negative coil current does not operate the relay.

| Column | Meaning |
|---|---|
| `s(x1.state)` | 0 released, 1 operating, 2 operated, 3 releasing |
| `s(x1.contact_closed)` | 1 while `com` is connected to `no` |
| `s(x1.coil_current)`, `s(x1.coil_voltage)`, `s(x1.p_coil)` | coil |
| `s(x1.i_contact)`, `s(x1.v_contact)`, `s(x1.p_contact)` | contact `com` to `no` |
| `s(x1.contact_overload)` | 1 while this contact carries more than `i_contact_max` |

## `generic_button_push`

Pins `a`, `b`. The drive `pressed` ([`.stim`](../api/library.md#driving-quantities)) is the travel of the key: the contact
switches at 0.6 on the way down and at 0.4 on the way back. `normally_closed=true` turns the contact round. Columns
`contact_closed`, `i_contact`, `v_contact`, `p_contact` and `n_transitions` (changes of the contact since the start;
a key that is down at time 0 counts as one).

## Bounce

`+bounce`: after each switch the contact changes 2 * `bounce_count` (3) more times within `bounce_time` (1 ms) and ends in
the new position. The times come from `seed`: the same seed gives the same times, two instances with one seed bounce
in step. Every switch of a run has other times. A coil or key that switches back during the bounce ends it.
The arm of the relay touches `no` and `nc` in turn while it bounces.
