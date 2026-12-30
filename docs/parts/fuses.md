# Fuses

A fuse follows its time-current curve: a small overload takes minutes, a short circuit milliseconds, and a hot
place makes it faster (LoHuWiKa#038). Part files: [library/parts/protection/](../../library/parts/protection/),
format: [SPEC section 13.6](../../library/SPEC.md#136-fuses-fuse).

```spice
* Short circuit on a 12 V supply with a 10 A blade fuse
V1 batt 0 12
R1 batt f 20m
XF1 f load generic_fuse_blade_regular rating_a=10
R2 load 0 3
S1 load 0 ctl 0 short
V2 ctl 0 PULSE(0 5 100m 1u 1u 10 20)
.model short SW(Ron=50m Roff=1meg Vt=2.5)
.tran 1m 500m
```

The run ends with one line per blown fuse, in the order of time:

```text
fuse F1 blew at t = <s> s, I = <A> A, T_element = <°C> °C
```

`F1` is the instance `XF1` without its `X`; in a subcircuit `X3.F1`. The line has no influence on the exit code.
`--ratings off` keeps it.

## Parts

| Part | Fuse | `rating_a` in A | Limits of the times from |
|---|---|---|---|
| [`generic_fuse_blade_maxi`](../../library/parts/protection/generic_fuse_blade_maxi.toml) | Blade fuse, maxi | 20, 30, 40, 50, 60, 70, 80 | ISO 8820-3 type E operating times |
| [`generic_fuse_blade_micro2`](../../library/parts/protection/generic_fuse_blade_micro2.toml) | Blade fuse, Micro2 | 5, 7.5, 10, 15, 20, 25, 30 | Micro2 datasheets, no standard value |
| [`generic_fuse_blade_mini`](../../library/parts/protection/generic_fuse_blade_mini.toml) | Blade fuse, mini | 2, 3, 4, 5, 7.5, 10, 15, 20, 25, 30 | ISO 8820-3 operating times |
| [`generic_fuse_blade_regular`](../../library/parts/protection/generic_fuse_blade_regular.toml) | Blade fuse, regular | 1, 2, 3, 4, 5, 7.5, 10, 15, 20, 25, 30, 35, 40 | ISO 8820-3 operating times |
| [`generic_fuse_cart_5x20_fast`](../../library/parts/protection/generic_fuse_cart_5x20_fast.toml) | Cartridge fuse 5x20 mm, fast | 0.125, 0.16, 0.2, 0.25, 0.315, 0.4, 0.5, 0.63, 0.8, 1, 1.25, 1.6, 2, 2.5, 3.15, 4, 5, 6.3, 8, 10 | IEC 60127-2 standard sheet 2 (quick-acting) |
| [`generic_fuse_cart_5x20_slow`](../../library/parts/protection/generic_fuse_cart_5x20_slow.toml) | Cartridge fuse 5x20 mm, slow | 0.125, 0.16, 0.2, 0.25, 0.315, 0.4, 0.5, 0.63, 0.8, 1, 1.25, 1.6, 2, 2.5, 3.15, 4, 5, 6.3, 8, 10 | IEC 60127-2 standard sheet 3 (time-lag) |
| [`generic_fuse_cart_6p3x32_fast`](../../library/parts/protection/generic_fuse_cart_6p3x32_fast.toml) | Cartridge fuse 6.3x32 mm, fast | 0.25, 0.5, 0.75, 1, 1.25, 1.5, 2, 2.5, 3, 4, 5, 6, 7, 8, 10 | UL 248-14 opening times |
| [`generic_fuse_cart_6p3x32_slow`](../../library/parts/protection/generic_fuse_cart_6p3x32_slow.toml) | Cartridge fuse 6.3x32 mm, slow | 0.25, 0.5, 0.75, 1, 1.25, 1.5, 2, 2.5, 3, 4, 5, 6, 7, 8, 10 | UL 248-14 opening times |
| [`generic_fuse_smd_0402_fast`](../../library/parts/protection/generic_fuse_smd_0402_fast.toml) | SMD fuse 0402, fast | 0.5, 0.75, 1, 1.5, 2, 3, 4 | typical SMD datasheets, no common standard |
| [`generic_fuse_smd_0402_slow`](../../library/parts/protection/generic_fuse_smd_0402_slow.toml) | SMD fuse 0402, slow | 0.5, 0.75, 1, 1.25, 1.5, 2, 2.5, 3, 4 | typical SMD datasheets, no common standard |
| [`generic_fuse_smd_0603_fast`](../../library/parts/protection/generic_fuse_smd_0603_fast.toml) | SMD fuse 0603, fast | 0.5, 0.75, 1, 1.5, 2, 2.5, 3, 3.5, 4, 5, 6 | typical SMD datasheets, no common standard |
| [`generic_fuse_smd_0603_slow`](../../library/parts/protection/generic_fuse_smd_0603_slow.toml) | SMD fuse 0603, slow | 0.5, 0.75, 1, 1.5, 2, 2.5, 3, 3.5, 4, 5, 6 | typical SMD datasheets, no common standard |
| [`generic_fuse_smd_1206_fast`](../../library/parts/protection/generic_fuse_smd_1206_fast.toml) | SMD fuse 1206, fast | 0.5, 0.75, 1, 1.5, 2, 2.5, 3, 3.5, 4, 5, 6, 7, 8 | typical SMD datasheets, no common standard |
| [`generic_fuse_smd_1206_slow`](../../library/parts/protection/generic_fuse_smd_1206_slow.toml) | SMD fuse 1206, slow | 0.5, 0.75, 1, 1.5, 2, 2.5, 3, 3.5, 4, 5, 6, 7, 8 | typical SMD datasheets, no common standard |
| [`generic_fuse_smd_2410_fast`](../../library/parts/protection/generic_fuse_smd_2410_fast.toml) | SMD fuse 2410, fast | 0.5, 0.75, 1, 1.5, 2, 2.5, 3, 3.5, 4, 5, 6, 7, 8, 10 | typical SMD datasheets, no common standard |
| [`generic_fuse_smd_2410_slow`](../../library/parts/protection/generic_fuse_smd_2410_slow.toml) | SMD fuse 2410, slow | 0.5, 0.75, 1, 1.5, 2, 2.5, 3, 3.5, 4, 5, 6, 7, 8, 10 | typical SMD datasheets, no common standard |

The limits are typed in by hand from the named sources, as quoted in public datasheets. Limits marked `assumed` in the
part file are no standard values: Micro2, SMD and the points at 10 times the rated current of 6.3x32 mm.
Resistances, heat capacities and thermal resistances are an **own fit** for the middle of a family, not the values of a
product. For a certain product use a copy of the part with its values, see [below](#own-curve).

## Model

- `R(T) = r_cold * (1 + tempco * (T - 25 °C))`; the loss `I² * R(T)` heats the element with `c_th`, and `r_th` takes
  the heat to `t_ambient`. At the melting temperature the fuse blows. Then it has 1 GOhm until the end of the run.
- Short pulses blow it by their I²t: in this time nearly no heat leaves the element.
- One time constant per fuse. Real curves have several, so times between the points of the curve are estimates.
- A run without `uic` starts in the final state of the operating point. A fuse that has its overload already there
  blows at 0 s. For a time let the current start later, as in the example.
- `.op`, `.dc` and `.ac` have no time: the fuse stays intact there, whatever its current.
- Not modelled: arc, breaking capacity, rated voltage, ageing, spread, heat from other fuses.

| Column | Meaning |
|---|---|
| `s(xf1.current)`, `s(xf1.power)` | current from `a` to `b`, loss |
| `s(xf1.temp_element)`, `s(xf1.temp_rise)` | element, and element above `t_ambient`; only until the fuse blows |
| `s(xf1.blown)` | 1 after the event |
| `s(xf1.t_blow)`, `s(xf1.i_blow)`, `s(xf1.temp_blow)` | time, current and temperature of the event, 0 before |

## Ambient temperature

`t_ambient` is a [drive](../../library/SPEC.md#63-driving-quantities-drives), 25 °C without `.stim`:

```spice
.stim XF1 t_ambient constant 85
```

The temperature of the board at the fuse comes from
[`lohuwika layout thermal`](../api/layout.md#tool-thermal-temperature-over-time-lohuwika037):

```sh
lohuwika layout thermal board.kicad_pcb --t-end 300 --csv heat.csv
```

```spice
.stim XF1 t_ambient pwl file=heat.csv col=T(F1.1)
```

The board does not know the loss of the fuse in the simulation: give it with `[[heat_source]]` if it matters.

Many fuses in parallel on one board, with the heat of the board: `lohuwika layout scenario`
([docs/api/layout.md](../api/layout.md#scenario-fuses-in-parallel-lohuwika039), LoHuWiKa#039).

## Own curve

Copy a part file into an own library and put `r_cold` of the product into the row of its rating. Then fit the other
two values to points that you measured or read from the datasheet:

```csv
multiple_in,t_blow_s
1.6,8
2,1.5
3.5,0.15
```

```sh
lohuwika-libcheck check --datasheet-points points.csv my_fuse.toml
```

It prints `r_th` and `c_th` for the default rating. The part file stays as it is. At least two different multiples;
a point that the best fit misses by more than a factor of 2 is E0921. Do not publish points of a datasheet.

`lohuwika-libcheck list library` lists all parts, with `--format=json` also the ratings of the fuses.

## Errors

| Code | Text |
|---|---|
| E0920 | `rating <a> A not available for '<id>'; allowed: <list>` |
| E0921 | `'<id>' <rating> A misses curve point <k>×I_N: blew at <t> s, allowed <t_min> to <t_max> s`; without an event `did not blow` |
| E0922 | `rating must be > 0` |
