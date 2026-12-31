# Inductor types

How inductor constructions differ, and how LoHuWiKa models it (LoHuWiKa#109).
Format: [SPEC.md section 13.4](../../library/SPEC.md#134-inductor-data-inductor).
Engine: [`magnetics.rs`](../../crates/lohuwika-core/src/magnetics.rs),
`Circuit::saturable_inductor`, `Circuit::coupled_inductors`, `Circuit::couple_saturating`, `Circuit::ferrite_bead`.

Which analysis uses which table in a netlist (LoHuWiKa#316):

| | Transient (`.tran`, `--shoot`, `test`) | Small signal (`.ac`, `.loop`, `.noise`) | Poles and zeros (`.pz`) | Harmonic balance (`.hb`) |
|---|---|---|---|---|
| `l_vs_current` | yes | yes, at the operating point | yes, at the operating point | yes |
| `l_vs_current` of coupled windings | yes | yes, at the operating point | yes, at the operating point | yes |
| Bead tables | no, warning | yes, at the operating point | no, warning | no, warning |

`.op` and `.dc` need no table: at DC an inductor is a short. Rules and formulas:
[SPEC.md section 13.4](../../library/SPEC.md#134-inductor-data-inductor).

All parts below are generic (`generic_*`, `quality = "draft"`, source kind
`estimate`). Values are for comparing constructions, not data of real
products.

## Comparison

| Construction | Library part | Saturation | Stray field | Typical use |
|---|---|---|---|---|
| `drum_unshielded` | [generic_inductor_drum_unshielded](../../library/parts/generic_inductor_drum_unshielded.toml) | moderate | largest of the wound types: field closes through air | cheap filters, away from sensitive loops |
| `drum_shielded` | [generic_inductor_drum_shielded](../../library/parts/generic_inductor_drum_shielded.toml) | sharp (ungapped ferrite): less than half the inductance 20 % above rated current | low | general power stages within rated current |
| `toroid` | [generic_inductor_toroid](../../library/parts/generic_inductor_toroid.toml) | soft (powder core, distributed gap) | low; the winding acts as one extra turn of the ring area (`winding_return`) | high current, mains filters |
| `gapped_ferrite` | [generic_inductor_gapped_ferrite](../../library/parts/generic_inductor_gapped_ferrite.toml) | slow: less than 10 % drop up to rated current | fringing field at the gap (`gap_position`, `gap_width_mm`) | power converters |
| `pot_core` | [generic_inductor_pot_core](../../library/parts/generic_inductor_pot_core.toml) | moderate | very low: core encloses the winding | sensitive analog, EMC |
| `coupled` | [generic_inductor_coupled](../../library/parts/generic_inductor_coupled.toml) | per winding; assumed curve, 7 % drop up to rated current | low; large with a gap in the outer leg, as in the part (`gap_position`) | multiphase converters (inverse coupling) |
| `thin_film_chip` | [generic_inductor_thin_film_chip](../../library/parts/generic_inductor_thin_film_chip.toml) | moderate | small | compact power at low inductance |
| `multilayer_chip` | [generic_inductor_multilayer_chip](../../library/parts/generic_inductor_multilayer_chip.toml) | early, gradual | small | signal and low-current supply filters |
| `ferrite_bead` | [generic_ferrite_bead](../../library/parts/generic_ferrite_bead.toml) | impedance collapses with DC current | small | HF suppression, not energy storage |
| `pcb_spiral` | [generic_inductor_pcb_spiral](../../library/parts/generic_inductor_pcb_spiral.toml) | none (air) | large, lowered by a ground plane below | RF, sensors, wireless |

## Saturation

`l_vs_current` lists the incremental inductance over DC current. The engine
integrates it to the flux and solves `v = dPhi/dt` in the transient. Above
the last point it uses the last value and adds one notice per inductor.
The parameter `inductance` of an instance is the value at 0 A and scales the whole table.
Example: `generic_inductor_gapped_ferrite` at 1 V reaches 5.858 A after 50 us. A constant 10 uH gives 5 A.

## Coupled inductor

Two windings, `M = k sqrt(L1 L2)`, sign by dot convention. In a netlist
(`lohuwika run --library`) the engine couples the two `L` elements of the part;
pins `p1` and `p2` are the dotted ends (LoHuWiKa#287). They saturate
together, see [below](#coupled-windings-that-saturate). With winding 2 open its
voltage is `k sqrt(L2 / L1)` times the voltage across L1. In an ideal
two-phase buck with equal self-inductance L, inverse coupling k < 0 and duty
cycle D <= 0.5, the phase current rises in its own on-time with slope
`Vin (1 - D + k D) / (L (1 - k^2))` instead of `Vin (1 - D) / L`. At D = 0.5
the ripple ratio is `(1 - D + k D) / ((1 - k^2)(1 - D))`; for k = -0.6 it is
0.625, the minimum over D. Test: 12 V, 500 kHz, 3 uH, D = 0.5: about 2.0 A
with single inductors, about 1.25 A coupled.

The source notes say "about 2 A to about 1 A" (ratio 0.5). At equal
self-inductance and k = -0.6 the ideal ratio cannot go below 0.625. Henry
set the C5 band to 0.625 +-10 % (2026-12-13, LoHuWiKa#136); see
`decisions/closed/2026-12-11-109-coupled-ripple-ratio.md`.

### Coupled windings that saturate

Since LoHuWiKa#328 `l_vs_current` counts for coupled windings too. A constant M next to a falling L would make energy from
nothing. So the engine divides the flux: each winding has a leakage part, and both have one common flux of the core. `phi(i)` is the
integral of the table, `s` the sign of the coupling, `n = sqrt(L2 / L1)` the turns of winding 2 per turn of winding 1:

- `phi1 = (1 - |k|) phi(i1) + |k| phi(i1 + s n i2)`
- `phi2 = n (1 - |k|) phi(n i2) + s n |k| phi(i1 + s n i2)`

What follows from that:

- At small currents it is `M = k sqrt(L1 L2)`, as without a table.
- With winding 2 open, winding 1 has exactly the inductance of the table. So the table is the one of a **single winding** (the first
  `L` element) with the other one open, as data sheets give it. A table for both windings in series is a different one.
- Inverse coupling: equal currents in both windings cancel in the core. Only the leakage parts saturate then, and both windings keep
  more inductance than one winding alone. Currents of opposite direction add up and saturate the core at half of the current.
- Different numbers of turns: the core saturates at the same ampere-turns, so winding 2 reaches a point of the table at `1 / n` of its
  current.

This is a model with one common path. A real core can saturate at different places, and its leakage paths go mostly through
air, so they saturate less than here. For those the data sheet has no numbers.

A current above the last point gives a notice per flux: `x1.l1`, `x1.l2`, and `x1.l1 with x1.l2` for the common one, whose current is
`i1 + s n i2`.

## Ferrite bead

`z_vs_frequency` (0 A) is scaled by `z_vs_current / z_vs_current(0 A)`
(derating, measured at `z_reference_frequency`). A small-signal analysis evaluates it at
the DC operating current. Generic bead at 100 MHz: 105 Ohm at 0 A, 15 Ohm at
1 A, 4 Ohm at the rated 3 A, each without the 50 mOhm of its DC resistance. The phase is that of the model,
L parallel to R: the tables have no phase.

A transient has no impedance over frequency. There the bead is its model with constant L and R, also at a high DC
current, and the engine warns. For a high current, give the instance smaller values, for example
`inductance=17.8n resistance=4.28` for 4 Ohm at 100 MHz.

A table over the frequency has no poles. So [`.pz`](../api/pole-zero.md) uses L and R of the model too, with a warning.

## PCB spiral

Modified Wheeler formula (Mohan et al., IEEE JSSC 34 (10), 1999):
`L = K1 mu0 n^2 d_avg / (1 + K2 rho)`, square K1 = 2.34, K2 = 2.75; hexagonal
2.33, 3.82; octagonal 2.25, 3.55. Generic part: 14 turns, 9.5 mm to 30 mm,
4.69 uH.

## Stray field

`stray_dipole` (A*m^2 per A), `stray_axis`, `gap_position`, `gap_width_mm`,
`winding_return`, `winding_return_radius`, `ground_plane_distance`. No effect in the engine.
[`lohuwika layout stray`](../api/layout.md#tool-stray-stray-field-of-inductors-lohuwika110) estimates with them
the voltage in nearby tracks. It adds the field of the air gap and the effect of the return wire itself, so
`stray_dipole` is the value without them.

## Source

Henry's notes on a video about inductor types (ticket LoHuWiKa#109, URL
`https://www.youtube.com/watch?v=RnZk9kaUJ9w` and part 1). Values used from
the notes: ripple about 2 A to about 1 A with inverse coupling k = -0.6;
bead 105 Ohm at 0 A, 15 Ohm at 1 A, 4 Ohm at rated current. Time stamps:
not recorded in the notes; open (to be added from the video). Text here is
in own words.
