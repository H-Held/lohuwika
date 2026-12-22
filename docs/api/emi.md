# Conducted emissions: `lohuwika emi`

What a circuit puts back into its supply, measured as in the laboratory: artificial network (LISN),
receiver with 9 kHz bandwidth, detectors, limit lines (LoHuWiKa#105). It is an estimate before the lab
test, no proof of conformity.

```sh
lohuwika run --library library circuit.cir -o run.csv
lohuwika emi run.csv --probe meas --period 5u --limit cispr25-5 --png emi.png
```

A complete example: [examples/emi-buck](../../examples/emi-buck/README.md).

## Artificial networks

One part per supply line. Pins: `line` (supply), `eut` (circuit), `meas` (receiver port), `gnd`. The
50 Ω of the receiver are part of the model.

| Part | Impedance at `eut` | For |
|---|---|---|
| [generic_lisn_50uh](../../library/parts/generic_lisn_50uh.toml) | 50 µH ∥ 50 Ω, 150 kHz to 30 MHz | CISPR 32, mains and DC |
| [generic_lisn_5uh](../../library/parts/generic_lisn_5uh.toml) | (5 µH + 1 Ω) ∥ 50 Ω | CISPR 25, vehicle supply |

- Both assume a supply without impedance. The filter towards the supply is not modelled.
- `generic_lisn_5uh`: a choke of 50 µH beside the 1 Ω carries the DC current (assumed). Without it the
  supply voltage would drop.
- Sources: nominal values of CISPR 16-1-2 from secondary sources. The standards were not opened.

## Command

`lohuwika emi <result> --probe <node> [options]`

`<result>`: CSV or binary table of `lohuwika run -o`, one run. `--thin` changes the spectrum: do not
use it.

| Option | Meaning |
|---|---|
| `--probe <node>` | node of the receiver port; `meas` or `v(meas)` |
| `--detector <list>` | comma list of `peak`, `qp`, `avg`; default: all |
| `--limit <name\|file>` | `cispr32-a`, `cispr32-b`, `cispr25-5` or a [file](#limit-files) |
| `--period <s>` | the last period of the run repeats without end, 33.3 ns to 50 ms |
| `--json <file>` | [result as JSON](#json), also a [check source](report.md#check-sources) of the PDF report |
| `--png <file>` | image: levels thin, limits thick, one colour per detector |

Standard output: the network the limit assumes, the 10 worst margins (level, limit, limit minus
level) and a verdict per detector: `PASS`, `FAIL`, `no limit` (no line for this detector, or no
measured frequency on it) or `not available`. Neighbours closer than 9 kHz count once in the list.
Without a limit: the highest level per detector.

Exit code: 0 no level above the limit, 1 input or output error, 2 invalid command line or limit, 3 a
level above the limit. `no limit` and `not available` do not fail: read the verdicts.

## Which signal

- **Settled converter:** use `--period` with the switching period. The levels are then the ones after
  a long time, from a short run. The run must be settled: what is left of the start counts as part of
  the period. The straight line between start and end of the period is taken out.
- **Period of the mains or a burst:** give the longest period that repeats, up to 50 ms.
- **Without `--period`:** the run as it is, start included, 0.45 ms or longer; `qp` needs 1 s.
  A run of 1 s takes about half a minute (8 threads), with `--period` less than a second.
- **Time step:** the voltage is a straight line between two rows. For 30 MHz use a step below about
  5 ns where the voltage changes. The adaptive steps do this at edges; else set `.tran` tmax.
- `.save v(meas)` keeps the file small.

## Receiver

Band B of CISPR 16-1-1: 150 kHz to 30 MHz.

- **Filter:** Gaussian, 6 dB down at ±4.5 kHz around the tuned frequency. The detectors see its
  envelope over time.
- **Tuning:** without period every 2 kHz; a line between two steps reads up to 0.3 dB low. With
  period on multiples of 1 / period, about every 2 kHz or every one.
- **`peak`:** largest envelope.
- **`qp`:** capacitor with 1 ms charge (63 % of the end value of a sine), 160 ms discharge, critically
  damped meter with 160 ms; the largest reading. Charge flows only while the carrier is above the
  capacitor voltage.
- **`avg`:** mean of the envelope.
- **Level:** dBµV of the rms value of a sine with this reading. -60 dBµV is the lowest value shown.

Pulse response of `qp` against pulses of 100 Hz: +4.5 dB at 1 kHz, -6.6 dB at 20 Hz, -10.6 dB at 10 Hz,
-21.2 dB at 2 Hz; inside the tolerance of the standard (values from secondary sources).

## Limit files

CSV with this header. `#` starts a comment, `# network: <part>` names the artificial network.

```csv
# network: generic_lisn_50uh
freq_hz,limit_dbuv,detector
150e3,66,qp
500e3,56,qp
500e3,-,qp
5e6,60,qp
30e6,60,qp
```

- Straight over the logarithm of the frequency between two rows of a detector.
- Two rows with the same frequency are a step; the lower limit counts there.
- `-` as limit ends the line: no limit up to the next row of this detector.

| Name | Content | File |
|---|---|---|
| `cispr32-a` | CISPR 32 class A, mains port, `qp` and `avg` | [cispr32-a.csv](../../library/emc/cispr32-a.csv) |
| `cispr32-b` | CISPR 32 class B, mains port, `qp` and `avg` | [cispr32-b.csv](../../library/emc/cispr32-b.csv) |
| `cispr25-5` | CISPR 25 class 5, voltage method, service bands up to 30 MHz | [cispr25-5.csv](../../library/emc/cispr25-5.csv) |

The values come from secondary sources. Check them against the edition you need.

## JSON

```json
{"tool": "emi", "emi_version": "1.0", "probe": "meas", "period_s": 5e-6, "rbw_hz": 9000.0,
 "limit": {"name": "cispr25-5", "network": "generic_lisn_5uh"},
 "verdicts": [{"detector": "peak", "result": "PASS", "worst_margin_db": 23.16}],
 "worst_margins": [{"detector": "avg", "freq_hz": 200000.0, "level_dbuv": 46.84,
                    "limit_dbuv": 50.0, "margin_db": 3.16}],
 "levels": [{"freq_hz": 200000.0, "peak_dbuv": 46.84, "qp_dbuv": 46.84, "avg_dbuv": 46.84}]}
```

`null`: no period, no limit, no network or no value.

## Errors

| Code | Text | Exit code |
|---|---|---|
| E1350 | `error E1350: run length <t> s too short for RBW 9 kHz; need at least 0.00045 s` | 1 |
| E1351 | `error E1351: node '<n>' not in result '<file>'` | 1 |
| E1352 | `error E1352: unknown limit '<name>'; use cispr32-a, cispr32-b, cispr25-5 or a file` | 2 |
| E1353 | `error E1353: period <t> s is longer than the run of <t> s`, or `... must be between 3.33e-8 s and 0.05 s` | 1 |
| E1354 | `error E1354: invalid limit file '<file>':<line>: <reason>` | 2 |
| E1355 | `error E1355: '<file>' is not a result of 'lohuwika run': <reason>` | 1 |

In Rust: `lohuwika_core::emi::measure`.
