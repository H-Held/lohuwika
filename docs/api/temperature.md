# Circuit temperature: `.temp`, `--temp`

One temperature for the whole circuit. Resistors with `tc1`/`tc2`, diodes and MOSFETs follow it. Default 27 degC: all
results are then the same as without this feature. Ticket: LoHuWiKa#218.

```spice
* hot divider
V1 a 0 5
R1 a b 1k
R2 b 0 1k tc1=1m
.temp 85
.op
.end
```

```sh
lohuwika run divider.cir              # 85 degC
lohuwika run divider.cir --temp -40   # -40 degC, notice: .temp is not used
```

## Lines

- `.temp <degC>`: one value, a number or `{expression}`. One line per netlist.
- `lohuwika run --temp <degC>`: wins over `.temp`. A wrong `.temp` line stays an error. When the values differ, a notice
  says that `.temp` is not used.
- Resistor: `R<name> <a> <b> <ohms> [tc1=<1/K>] [tc2=<1/K^2>] [tnom=<degC>]`.
- Diode model: `eg` (default 1.11 eV), `xti` (default 3), `tnom`. MOSFET model: `phi` (default 0.6 V), `tnom`.
- `tnom`: temperature of the given values, default 27. In library parts always 27.
- `temper` in netlist expressions and `temp` in expressions of [library parts](library.md): the circuit temperature.
  A `.param temper=...` of the netlist wins over it.
- `.options temp=` and `.options tnom=` are not supported.

## Formulas

`T`, `Tnom` in K, `dT = T - Tnom`, `r = T/Tnom`. Every device keeps its values at `T = Tnom = 27 degC` bit by bit.

| Device | Formula | Source |
|---|---|---|
| Resistor | `R(T) = R * (1 + tc1*dT + tc2*dT^2)` | [1] |
| Diode, saturation current | `Is(T) = Is * exp((r - 1)*eg/(n*Vt(T)) + (xti/n)*ln(r))` | [1], [2] |
| Diode, thermal voltage | `Vt(T) = 0.02585 V * T / 300.15 K` | `k*T/q`, tied to the value of the engine at 27 degC |
| MOSFET level 1, transconductance | `kp(T) = kp * r^(-3/2)` | [1], [2] |
| MOSFET, band gap | `Eg(T) = 1.16 - 7.02e-4 * T^2/(T + 1108)` in eV | [2] |
| MOSFET, surface potential | `phi(T) = phi*r - 3*Vk*ln(r) - Eg(Tnom)*r + Eg(T)`, `Vk = k*T/q` | [2] |
| MOSFET, threshold | `vto(T) = vto + (Eg(Tnom) - Eg(T))/2 + s*(phi(T) - phi)/2`, `s` = 1 for NMOS, -1 for PMOS | [3], with `gamma` = 0 |
| Body diode of a MOSFET in a part | `is(T) = is * exp((Eg(Tnom)*r - Eg(T))/Vk)` | [2] |

1. [ngspice manual](https://ngspice.sourceforge.io/docs/ngspice-html-manual/manual.xhtml), section on the temperature.
2. [PSpice reference guide](https://www.engineering.upenn.edu/~jan/spice/PSpice_ReferenceguideOrCAD.pdf), equations for
   temperature effects of diode and MOSFET.
3. MathWorks, [SPICE NMOS](https://www.mathworks.com/help/sps/ref/spicenmos.html) and
   [SPICE PMOS](https://www.mathworks.com/help/sps/ref/spicepmos.html).

- `Vk` uses the exact constants `k` and `q`. The diode uses 25.85 mV at 27 degC, `k*T/q` is 25.865 mV: the exponent of
  its `Is(T)` differs by 0.06 % from a program with `k*T/q`.
- Example, 27 to 125 degC with default values: `kp` * 0.655, `vto` of an NMOS -98.6 mV, `vto` of a PMOS +127.6 mV.
- **Not compared with ngspice.** The tests compare with the formulas, calculated a second time.

## What each command does

| Command | Temperature |
|---|---|
| `.op`, `.dc`, `.ac`, `.tran`, `--shoot`, `--fast`, `live`, `cosim` | device values at the circuit temperature |
| [`.dc temp`](dc-sweep.md) | builds the circuit again for each point. Wins over `.temp` and `--temp`, with a notice |
| [`.pz`](pole-zero.md) | poles and zeros at the operating point of the temperature |
| [`.noise`](noise-analysis.md) | device values and thermal noise `4*k*T/R` at the circuit temperature |
| [`.step`](step.md) | the same for all steps. `.temp {t}` with `.step param t ...` changes it per step. `.step temp` is not supported |
| [`--mc`, `--wc`](tolerance.md) | the tolerance applies to the value at `tnom`, then the factor of the temperature. A [part parameter](tolerance.md#part-parameters) of `.tol` varies its value at 27 degC, the column shows that value |
| [`robust`](robust.md), [`test`](test.md), [`fit`](fit-parameters.md) | `.temp` of the netlist. No option `--temp`. `fit` gives the values at 27 degC |
| `library-test` | always 27 degC |
| [`run --cache`](cache.md) | the temperature is part of the key |
| [Power monitors](power-monitor.md) | the die temperature register shows the circuit temperature |

## What does not follow the temperature

A run away from 27 degC gives a notice when the circuit has one of these:

- **BJT** (`Q`): all values stay at 27 degC.
- **Switches** (`S`, `SW` in parts).
- **Power MOSFET** ([`VDMOS`](vdmos.md)).
- **Library parts without a temperature:** no diode, no MOSFET, no `tc1`/`tc2` and no `temp`, for example
  `generic_opamp`. Parts of only R, C, L and sources are ideal: no notice.
- **Library parts with a drive in degC** (`ambient_temp`, `cell_temp`: LED, incandescent lamp, DC motor, batteries, solar
  panel): the part models its own temperature. Its elements stay at 27 degC, else the temperature would count twice. The
  drive does **not** follow `.temp`; the notice names it when it has no `.stim` line. Set both:

```spice
.temp 85
.stim X1 ambient_temp constant 85
```

No notice, always the same value:

- R without `tc1`/`tc2`, C, L, sources, controlled and behavioral sources.
- Charge elements (`type = "charge"`) and `ddt()` in parts, unless their expression uses `temp`. A part of nothing else
  gives the notice above.
- Diode `bv`, `ibv`, `nbv`, `rs`, `cjo`, `vj`, `m`, `tt`. The diode carries `ibv` at `bv` at every temperature; the
  slope of the breakdown is `nbv` * 25.85 mV.
- MOSFET `lambda`, `rd`, `rs`, capacitances.

There is no self-heating and no thermal network.

## Errors

| Code | Meaning | Wrong | Right |
|---|---|---|---|
| E0510 | `temperature below absolute zero: <value>`: `.temp`, `--temp`, `tnom` or `.dc temp` at or below -273.15 | `.temp -300` | `.temp -40` |
| E0511 | `.temp given twice (line <a>, line <b>)` | two `.temp` lines | one line, or `.dc temp` |

Exit code 1, no result file. A wrong `--temp` is a wrong command line: exit code 2.
Without a code: `.temp: the value depends on the temperature itself` (`.temp {temper+1}`), `<r>: resistance <value> at
<T> degC` (`tc1`, `tc2` give 0 Ohm or less).

## For Rust programs

`ImportOptions::temperature` is `--temp`. Flatten the netlist with `ImportOptions::flatten`, then `temper` has the same
value. `Simulation::temperature` is the used temperature, `Simulation::temperature_notices` has the notices.
