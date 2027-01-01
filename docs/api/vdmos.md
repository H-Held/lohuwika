# Power MOSFET (VDMOS)

Power transistor with gate resistance, nonlinear Miller capacitance, body diode and leakage. Parameters as in
ngspice, so its models can be used unchanged. Ticket: LoHuWiKa#221.

```spice
gate driver, FET and load
Vin vin 0 24
Rl vin d 10
M1 d g 0 fet
Vg drv 0 PULSE(0 10 1u 10n 10n 5u 12.5u)
Rg drv g 10
.model fet VDMOS(nchan vto=2.2 kp=60 rd=4m rs=3m rg=1.5 cgdmin=20p cgdmax=1.2n a=0.8 cgs=1.5n cjo=0.9n is=2p bv=60)
.tran 10n 25u
.end
```

`M<name> <drain> <gate> <source> <model>`. A fourth node is allowed when it is the source node. No `w`, `l` or `m`.

## Parameters

Defaults are those of ngspice 46.

| Parameter | Meaning | Unit | Default |
|---|---|---|---|
| `nchan`, `pchan` | type, a flag without a value | - | `nchan` |
| `vto` | threshold | V | 3 (`pchan`: -3) |
| `kp` | transconductance, > 0 | A/V² | 20 (`pchan`: 10) |
| `lambda` | channel length modulation | 1/V | 0 |
| `theta` | mobility reduction by the gate voltage | 1/V | 0 |
| `mtriode` | factor on Vds in the linear range | - | 1 |
| `ksubthres` | slope of the weak inversion | V | 0.1 |
| `subshift` | shift of the weak inversion | V | 0 |
| `rd`, `rs`, `rg` | series resistances | Ohm | 0 |
| `rds` | resistance from drain to source, leakage | Ohm | 1e15 |
| `cgs` | gate-source capacitance, constant | F | 1.4n |
| `cgdmin`, `cgdmax` | limits of the gate-drain capacitance | F | 20p, 2n |
| `a` | steepness of the change between them | 1/V | 1 |
| `is`, `n`, `rb` | body diode: saturation current, emission coefficient, series resistance | A, -, Ohm | 1e-14, 1, 0 |
| `bv`, `ibv`, `nbv` | breakdown of the body diode; `nbv` does not follow `n` here | V, A, - | none, 1e-10, 1 |
| `cjo`, `vj`, `m`, `fc`, `tt` | charge of the body diode | F, V, -, -, s | 0.5n, 0.8, 0.5, 0.5, 0 |

## Equations

For `Vds >= 0`, voltages at the inner nodes; `pchan` is the mirror.

- `ov = ksubthres * ln(1 + exp((Vgs - vto - subshift) / ksubthres))`
- `beta = kp * (1 + lambda*Vds) / (1 + theta * max(Vgs - vto, 0))`, `u = mtriode * Vds`
- `Id = beta * u * (ov - u/2)` for `u < ov`, else `beta/2 * ov²`
- `Vds < 0`: drain and source change places, `lambda*Vds` keeps its sign (not below -1).
- `Cgd(v) = y + s * tanh(a*v)` for `v = Vgd > 0`, else `y + s * atan(a*v)`, with
  `s = (cgdmax - cgdmin) / (1 + pi/2)` and `y = cgdmax - s`. The solver integrates its charge, the integral of `Cgd`.
- Body diode with `rb` and `rds` sit at the outer nodes, outside of `rd` and `rs`. The thermal voltage is 25.85 mV.

Sources: H. Shichman, D. Hodges, IEEE JSSC 3 (1968) 285 for the two ranges; ngspice manual, chapter "Power MOSFET
model (VDMOS)" for parameters and form of the model. Position of the elements, defaults and signs: measured with ngspice 46.

## Compared with ngspice 46

[Test data](../../crates/lohuwika-cli/tests/data/vdmos/) with netlists, reference and the script that makes it.

| What | Largest difference |
|---|---|
| Id(Vds) for 3 gate voltages, Id(Vgs), P-channel in both directions | 1e-9 relative |
| Gate charge up to 10 V | 1e-5 relative |
| Leakage with `rds` = 1 MOhm | 1e-6 relative |

## Limits

- **Temperature:** the model stays at 27 degC (notice with [`.temp`](temperature.md)).
- **Noise:** `rd`, `rs`, `rg`, `rb`, `rds` and the body diode have [noise](noise-analysis.md), the channel has none (warning).
- **Ratings** (`vmax`, `imax`, `pmax`, `pavg`) are not supported on a VDMOS: error.
- **Speed:** the charge runs on the general solver, not on the compiled one (`--timing`: `charge element`).
- `tt` of the body diode also acts in breakdown, as in SPICE. With `bv` and `tt` together a hard overshoot gives large
  currents without a meaning.
- No quasi-saturation (`rq`, `vq`), no thermal model. These and other parameters are an error, also the ones that
  ngspice only reads as information (`ron`, `qg`, `mfg`).
- Inner nodes `m1#drain`, `m1#gate`, `m1#source`, `m1#body_diode` appear as columns when their resistance is above 0.

## Errors

| Message | Cause |
|---|---|
| `E0540: VDMOS <model>: cgdmin > cgdmax` | limits exchanged, or only one given and the default of the other does not fit |
| `E0541: VDMOS <model>: kp must be > 0` | `kp` 0 or negative |
| `<name>: model parameter '<p>' of model '<model>' is not supported` | unknown parameter |
| `<name>: expected drain, gate and source nodes` | fourth node is not the source |

All with exit code 1.
