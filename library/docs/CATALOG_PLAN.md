# Planned generic parts: loads, sources, interference

This is the plan for the generic part catalogue beyond the first 24 parts.
Every entry becomes a `generic_*` part file that follows [SPEC.md](../SPEC.md).
Tasks: LIB-05 to LIB-08 in [docs/TASKS.md](../../docs/TASKS.md).

## Principles

- **Generic, not vendor parts.** A part describes a kind of device
  (`generic_battery_li_ion`), not a product. Real products may appear in
  `compatible`.
- **Any number of instances.** A part is a definition; a board or a project can
  use it as often as needed, each instance with its own parameters.
- **Two ways to attach.** As a symbol on the schematic (on-board part), or as
  an off-board device attached to connector pins in the project sidecar file
  `<project>.lohuwika.toml` (fan on J3, battery on J1, motor on J5). Off-board
  devices never touch the KiCad files.
- **Every parameter adjustable** within its declared range, per instance, and
  sweepable for variants and Monte Carlo.
- **Every driving quantity has a stimulus mode** (see below), so a solar panel
  can see a constant irradiance, a step list or a whole day profile.
- **Switchable detail** through `features`: for example `thermal`, `aging`,
  `saturation`, `inrush`, `regeneration`.

## Stimulus modes for driving quantities

Driving quantities are inputs such as irradiance, wind speed, load torque,
ambient temperature, duty cycle, state of charge at start.

| Mode | Example |
|---|---|
| `constant` | irradiance = 800 W/m2 |
| `steps` | torque 0.1 N m for 2 s, then 0.4 N m |
| `ramp` | wind 3 to 12 m/s in 10 s |
| `pwl` / `curve` | CSV file with time and value |
| `sine` | ripple on a supply, mains-frequency load |
| `profile` | named profile shipped with the library: day irradiance, gusty wind, urban e-scooter drive cycle |
| `random` | band-limited noise with seed, for robustness runs |

Rules and arguments: [SPEC section 6.3](../SPEC.md#63-driving-quantities-drives). Shipped profiles, all
synthetic, in [profiles/](../profiles/): `day_irradiance` (W/m2, 24 h), `gusty_wind` (m/s, 600 s),
`urban_scooter_drive` (km/h, 600 s).

## Loads

| Part id | Model | Key parameters | Features |
|---|---|---|---|
| `generic_fan_4pin` (exists) | current vs. duty curve, tach output, PWM input | rated voltage, current, rpm | inrush |
| `generic_fan_2pin`, `generic_fan_3pin` | DC fan, with and without tach | voltage, current | inrush |
| `generic_led` (exists), `generic_led_strip` (exists), `generic_rgb_led_addressable` (exists) | diode curve, per-metre current, protocol state machine | Vf, If, length, segments | thermal, voltage drop |
| `generic_lamp_incandescent` (exists) | tungsten resistance vs. filament temperature, thermal time constant | rated voltage and power, cold/hot ratio | inrush (always on) |
| `generic_potentiometer` (exists) | track with a moving tap, linear and audio tapers | total, end and wiper resistance, taper, rated power | |
| `generic_pump_centrifugal` | DC or BLDC motor plus load torque proportional to speed squared | flow at rated speed, head, motor data | dry-run |
| `generic_motor_dc` (exists) | R, L, kE/kT, inertia, load torque, driven shaft; powers and losses as signals | R, L, kE, kT, inertia, friction | brush_drop, coulomb_friction, thermal, speed_input |
| `generic_motor_bldc` (exists) | trapezoidal back-EMF, three phases | Kv, phase R/L, poles | |
| `generic_motor_bldc_3ph` (exists) | phase voltages and currents, sine or trapezoidal back-EMF, motor and generator | kE, phase R/L, pole pairs, inertia | speed_input |
| `generic_motor_hub_bldc` (exists) | e-scooter / e-bike hub motor with controller and vehicle, motoring and braking | kE, R, wheel diameter, vehicle mass, current limits | regeneration, cruise |
| `generic_motor_stepper` (exists) | two-phase hybrid stepper; powers, torque and steps as signals | step angle, phase R/L, torque per ampere, detent torque | detent |
| `generic_motor_pmsm` | synchronous motor (permanent magnet), dq model | Ld, Lq, flux, poles | saturation |
| `generic_motor_ac_3ph` (exists) | three-phase induction motor, two-axis model | Rs, Rr, Lls, Llr, Lm, pole pairs, inertia | delta |
| `generic_motor_ac_1ph` (exists) | single-phase induction motor with auxiliary winding, capacitor outside | as 3ph, plus auxiliary R and L, turns ratio | |
| `generic_relay` (exists) | coil with pull-in and drop-out current, changeover contact, operate and release time | R, L, pull-in/drop-out voltage, times, contact resistance | bounce |
| `generic_button_push` (exists) | contact with hysteresis, driven by the travel of the key | contact resistance, normally closed | bounce |
| `generic_solenoid` | coil with plunger force, release time | R, L, pull-in/drop-out voltage | |
| `generic_servo_hobby` (exists) | pulse width to angle, position loop with limited speed, stall, supply current | pulse range, angle range, speed, stall torque, currents | |
| `generic_heater_resistive` | resistance with temperature coefficient and thermal mass | power, TCR | thermal |
| `generic_load_custom` (exists) | fixed value, curve, formula or state machine | | |

## Sources and storage

| Part id | Model | Key parameters | Features |
|---|---|---|---|
| `generic_battery_li_nmc`, `generic_battery_li_lfp` (exist) | open-circuit voltage vs. state of charge, R0 plus two RC pairs, cells in series and parallel, current and voltage limits. One part per chemistry; NCA is not included | capacity, cells, SoC at start | temperature, protection |
| `generic_battery_lipo` | same structure, another curve | as above | as above |
| `generic_battery_lead_acid` (exists) | same structure, Peukert effect | capacity, cells | temperature, protection |
| `generic_battery_nimh` (exists) | same structure | capacity, cells | temperature, protection |
| `generic_battery_primary_alkaline` (exists) | not rechargeable, internal resistance rising with discharge | capacity, cells | temperature, protection |
| `generic_battery_primary_lithium` | lithium coin cell, as the alkaline part | capacity | |
| `generic_supercapacitor` | capacitance with ESR and leakage, two-branch model | C, ESR, rated voltage | |
| `generic_solar_panel` (exists) | single-diode model with irradiance and temperature, cells in series | Voc, Isc, Vmp, Imp, cells, temperature coefficients | shading (per substring), bypass diodes |
| `generic_wind_turbine` (exists) | power coefficient over tip speed ratio (parabola), rotor inertia, gear, permanent-magnet generator with DC output | rotor diameter, `cp_max`, inertia, generator constant | rectifier, power limit |
| `generic_generator_hub_bldc` | no own part: `generic_motor_hub_bldc` with `regeneration`; dynamo: `generic_motor_bldc_3ph` | | |
| `generic_mains_supply` | sine source with impedance, sags and swells | voltage, frequency, source impedance | flicker, harmonics |
| `generic_power_supply_lab` (exists) | constant voltage / constant current with transitions | V, I limit, slew, sink current | |

## Interference and fields

| Part id | Model | Key parameters |
|---|---|---|
| `generic_noise_ripple` (exists), `generic_noise_burst` (exists) | conducted noise on a node | amplitude, frequency, repetition |
| `generic_noise_surge` | combination-wave shaped surge (1.2/50 us voltage, 8/20 us current shape) | peak, source impedance |
| `generic_noise_esd` | human-body-model shaped discharge | voltage, discharge network |
| `generic_noise_eft` | fast transient burst | amplitude, burst frequency |
| `generic_field_wire` | external current-carrying wire near the board; induces voltage into board loops through mutual inductance (needs INT-04) | current waveform, position, direction |
| `generic_field_coil` | external coil or motor stray field as a magnetic dipole | moment waveform, position, orientation |
| `generic_field_uniform` | uniform alternating magnetic field (mains hum test) | flux density, frequency, orientation |

Standards are only named as the source of the waveform shape; their text is
never copied.

## Acceptance (per part)

- Validates with `lohuwika-libcheck check --deny-warnings`.
- `quality = "draft"` until values are checked against a cited source; then
  `datasheet` or `measured`.
- At least one reference test per stimulus mode the part supports, simulated
  by the engine once LIB-01 is done.
- Negative tests: out-of-range parameters, missing profile file, a feature
  that requires another feature.
