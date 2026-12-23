# Solar panel

Part `generic_solar_panel`: photovoltaic module with irradiance, cell temperature and partial shade. Ticket:
LoHuWiKa#236. Part file: [generic_solar_panel.toml](../../library/parts/sources/generic_solar_panel.toml).

```spice
* A day of light on a 60-cell module with a 4 Ohm load
X1 pv 0 generic_solar_panel voc=37 isc=9 vmp=30 imp=8.3
.stim X1 irradiance profile day_irradiance
R1 pv 0 4
.tran 60 86400
```

Pins `p`, `n`. The four values of the module at 1000 W/m2 and 25 degC are enough: the part computes the diode and
the series resistance from them (single-diode model, formulas in the part file).

| Parameter | Default | Meaning |
|---|---|---|
| `voc`, `isc`, `vmp`, `imp` | 37 V, 9 A, 30 V, 8.3 A | open circuit, short circuit, maximum power point |
| `cells_per_substring` | 20 | cells in series in each of the three substrings: 20 for 60 cells |
| `n_ideality`, `eg` | 1.3, 1.12 | ideality factor; band gap in eV |
| `r_sh` | 500 Ohm | shunt resistance |
| `tc_isc` | 0.0005 1/K | temperature coefficient of the short-circuit current |
| `area` | 1.6 m^2 | for the efficiency |
| `i_s_bypass`, `r_bypass` | 1 uA, 5 mOhm | bypass diodes, only with `+shading` |

Drives: `irradiance` (W/m2, 1000), `cell_temp` (degC, 25) and, with `+shading`, `shade_1`, `shade_2`, `shade_3` (1 is full
light, 0 is dark). `+shading` adds a bypass diode per substring.

| Column | Meaning |
|---|---|
| `s(x1.v_mod)`, `s(x1.i_mod)`, `s(x1.p_mod)` | module; current and power are positive when it delivers |
| `s(x1.i_ph)`, `s(x1.i_diode)`, `s(x1.i_shunt)` | currents of the model, mean of the three substrings |
| `s(x1.p_irr_in)`, `s(x1.efficiency)` | light on the module in W, efficiency in % |
| `s(x1.n_bypass)` | bypass diodes with more than 1 % of `isc` |

- **Values that do not fit.** `vmp` must be below `voc`, `imp` below `isc - vmp / r_sh`, and the series resistance from
  the formula must not be negative. Else the run stops with E1472, and the name of the limit says which relation
  is wrong, for example `limit 'vmp_below_voc': min must not be above max`. For a series resistance below 0
  lower `n_ideality` or `vmp`.
- The curve goes through `voc`, and through `vmp` and `imp` within 0.5 %. Its highest power can lie a little beside `vmp`:
  0.2 V with the default values.
- To find the maximum power point, sweep the voltage with a slow PWL source in `.tran`.

Not modelled: capacitance and breakdown of the cells, spectrum and angle of the light, heating by the light.
