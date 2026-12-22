# Conducted emissions of a buck converter

A buck converter 12 V to 5 V, 200 kHz, 1 A on a vehicle supply line, with the artificial network
`generic_lisn_5uh` between supply and circuit. Measured as in CISPR 25 class 5
([docs/api/emi.md](../../docs/api/emi.md), LoHuWiKa#105).

| File | Content |
|---|---|
| `circuit.cir` | with input filter: 10 µF, 10 µH, damped with 1 Ω and 47 µF |
| `no-filter.cir` | without input filter |
| `converter.inc` | the converter of both |

```sh
lohuwika run --library library examples/emi-buck/circuit.cir -o emi.csv
lohuwika emi emi.csv --probe meas --period 5u --limit cispr25-5 --png emi.png
```

Expected worst margin (limit minus level), all at 200 kHz with the average detector:

| Circuit | Level | Limit | Margin | Verdict |
|---|---|---|---|---|
| `circuit.cir` | 47 dBµV | 50 dBµV | 3 dB | PASS |
| `no-filter.cir` | 91 dBµV | 50 dBµV | -41 dB | FAIL |

The parts of the filter are ideal: no winding capacitance, no coupling. A real filter damps less above
some MHz.
