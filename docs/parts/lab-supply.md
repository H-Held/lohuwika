# Laboratory power supply

Part `generic_power_supply_lab`: adjustable voltage with a current limit, for example to charge a
battery or to start a prototype with a safe current. Ticket: LoHuWiKa#235. Part file:
[generic_power_supply_lab.toml](../../library/parts/sources/generic_power_supply_lab.toml).

```spice
* 0 V, then 5 V from 1 ms on, at most 0.5 A
X1 vcc 0 generic_power_supply_lab slew_rate=1k
.stim X1 v_set steps 0:0 1m:5
.stim X1 i_limit constant 0.5
R1 vcc 0 20
.tran 10u 20m
```

Pins: `p`, `n`. Drives ([`.stim`](../api/library.md#driving-quantities)):

| Drive | Range | Default | Meaning |
|---|---|---|---|
| `v_set` | 0 to 60 V | 12 | set voltage |
| `i_limit` | 0 to 10 A | 1 | current limit |
| `enable` | 0 to 1 | 1 | output on from 0.5 upwards |

| Parameter | Default | Meaning |
|---|---|---|
| `r_out` | 5 mOhm | output resistance |
| `c_out` | 10 uF | capacitor across the terminals |
| `slew_rate` | 10 kV/s (10 V/ms) | largest rate of change of the set voltage |
| `sink_current` | 0 A | largest current the supply takes back |
| `cc_knee` | 0.01 | width of the soft current limit, as a fraction of `i_limit` |

| Column | Meaning |
|---|---|
| `s(x1.mode)` | 0 off, 1 constant voltage, 2 constant current; 1 also while the supply sinks |
| `s(x1.v_out)`, `s(x1.i_out)`, `s(x1.p_out)` | output; current and power are positive when the supply delivers |
| `s(x1.v_set_eff)` | set voltage after the slew limit |
| `s(x1.i_limit_eff)` | current limit, 0 while the output is off |

- The load resistance at the crossover is `v_set / i_limit`. There the current is 0.7 % below the limit
  with the default `cc_knee`.
- `c_out` is not behind the current limit. A sudden short circuit discharges it first, and `i_out` shows
  this current too, as with a real supply.
- Without `sink_current` only the load discharges `c_out`: with a small load the output falls slowly
  after a lower `v_set`.
- With `enable` 0 the output is open (1 GOhm). After it the set voltage starts from 0 V again.
- In the operating point the output is already at `v_set`. For a start from 0 V use `.stim`.

Not modelled: dynamics of a real regulator, remote sense, ripple, protection diodes. A load that forces a
current above the limit drives the output below 0 V.
