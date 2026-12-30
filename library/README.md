# LoHuWiKa part library

Open part library for the LoHuWiKa circuit simulator: the file format, a
validator, generic parts, load models and guides.

| Path | Content |
|---|---|
| [SPEC.md](SPEC.md) | Format specification 0.2 (TOML) |
| [schema/](schema/) | JSON Schemas of part files and manifests, for editors and tools |
| [library.toml](library.toml) | Manifest of the generic library |
| [parts/](parts/) | Generic standard parts (`generic_*`) |
| [parts/loads/](parts/loads/) | Consumers: addressable LED, 1-Wire sensor, fan, motors (as generators: [docs](../docs/parts/generator-motors.md)), LED strip, template |
| [comm/tolerances.toml](comm/tolerances.toml) | Timing tolerance per communication protocol ([docs](../docs/api/comm-tolerance.md)) |
| [emc/](emc/) | Limit lines for conducted emissions ([docs](../docs/api/emi.md)) |
| [profiles/](profiles/) | Synthetic profiles for driving quantities ([SPEC](SPEC.md#63-driving-quantities-drives), LoHuWiKa#012) |
| [parts/noise/](parts/noise/) | Interference sources |
| [parts/controls/](parts/controls/) | Lamp and potentiometer ([docs](../docs/parts/led-lamp-potentiometer.md)); Relay and push button ([docs](../docs/parts/relay-button.md)) |
| [parts/sources/](parts/sources/) | Supplies and storage: laboratory supply ([docs](../docs/parts/lab-supply.md)); solar panel ([docs](../docs/parts/solar-panel.md)); battery packs ([docs](../docs/api/library.md#batteries)); wind turbine ([docs](../docs/parts/wind-turbine.md)) |
| [parts/protection/](parts/protection/) | Fuses: blade, cartridge, SMD ([docs](../docs/parts/fuses.md)) |
| [parts/actuators/](parts/actuators/) | Hobby servo ([docs](../docs/parts/servo.md)) |
| [spice/interference.lib](spice/interference.lib) | Mains, odd mains loads, burst, surge, ESD, RF and Wi-Fi coupling as SPICE subcircuits ([docs](../docs/parts/interference.md), LoHuWiKa#104) |
| [../crates/lohuwika-libcheck/](../crates/lohuwika-libcheck/) | Validator `lohuwika-libcheck` (Rust; format and validation in [../crates/lohuwika-libformat/](../crates/lohuwika-libformat/)) |
| [tests/](tests/) | Positive (`valid/`), negative (`invalid/`) and merge tests of the validator |
| [docs/GUIDE_CREATE_PART.md](docs/GUIDE_CREATE_PART.md) | Writing a part by hand |
| [docs/AGENT_GUIDE.md](docs/AGENT_GUIDE.md) | Step-by-step guide for AI agents |
| [docs/MERGING.md](docs/MERGING.md) | Using several libraries together |
| [docs/ERRORS.md](docs/ERRORS.md) | Index of diagnostic codes |

## Build and run the validator

From the repository root (a stable Rust toolchain, see [crates/README.md](../crates/README.md)):

```sh
cargo build --release -p lohuwika-libcheck
cargo test -p lohuwika-libformat -p lohuwika-libcheck

target/release/lohuwika-libcheck check library/
target/release/lohuwika-libcheck explain E0004
target/release/lohuwika-libcheck check --format=json library/parts/generic_resistor.toml
target/release/lohuwika-libcheck merge -o out/ library other-library
```

`cargo run --release -p lohuwika-libcheck -- check library/` builds and runs it in one step.

| Command | Purpose |
|---|---|
| `check [--format=json] [--deny-warnings] <path>...` | Validate files, directories or manifests |
| `explain <code>` | Long explanation with a wrong and a correct example |
| `codes [--format=json]` | List all diagnostic codes |
| `merge [--on-conflict=error\|first\|last] [--force] -o <dir> <library>...` | Merge libraries |
| `selftest` | Check that every code is documented |

Exit codes: `0` no errors, `1` errors found (or warnings with
`--deny-warnings`), `2` usage error, `3` output could not be written.

Diagnostics look like this:

```
error[E0081]: unknown name `resistence` in `r` in [model] (`R`, resistor)
  --> library/parts/generic_resistor.toml:64:18
   |
64 | params = { r = "{resistence}" }
   |                  ^^^^^^^^^^
   = hint: did you mean `resistance`?
```

## Status of the parts

All parts are `quality = "draft"`: their values are textbook values, author
estimates or typical datasheet values that have not been checked against
one specific document revision. The engine does not simulate library parts
yet (roadmap stage 2); reference tests are checked for structure only.

| Group | Parts |
|---|---|
| Passive | `generic_resistor`, `generic_capacitor` (features `esr`, `esl`), `generic_capacitor_electrolytic`, `generic_inductor` (feature `dcr`) |
| Semiconductors | `generic_diode`, `generic_led`, `generic_zener`, `generic_npn`, `generic_pnp`, `generic_nmos`, `generic_pmos` |
| Analog and power | `generic_opamp`, `generic_comparator`, `generic_ldo_regulator`, `generic_switch` |
| EMC | `generic_lisn_50uh`, `generic_lisn_5uh` |
| Sensors | `generic_power_monitor_20bit`, `generic_power_monitor_20bit_i2c`, `generic_power_monitor_20bit_spi` |
| Loads | `generic_rgb_led_addressable`, `generic_temp_sensor_1wire`, `generic_fan_4pin`, `generic_motor_dc`, `generic_motor_ac_3ph`, `generic_motor_ac_1ph`, `generic_motor_bldc`, `generic_motor_bldc_3ph`, `generic_motor_hub_bldc`, `generic_motor_stepper`, `generic_led_strip`, `generic_load_custom` |
| Actuators | `generic_servo_hobby` |
| Sources | `generic_wind_turbine` |
| Noise | `generic_noise_ripple`, `generic_noise_burst` |
| Batteries | `generic_battery_li_nmc`, `generic_battery_li_lfp`, `generic_battery_lead_acid`, `generic_battery_nimh`, `generic_battery_primary_alkaline` |

## Licences

- Part data (`parts/`, `tests/` fixtures, `library.toml`): CC BY 4.0, see
  [LICENSE](LICENSE), unless a file states otherwise.
- Validator code (`crates/lohuwika-libformat`, `crates/lohuwika-libcheck`):
  Apache-2.0 with Commons Clause, see the repository [LICENSE](../LICENSE).
- Third-party code: see [THIRD_PARTY.md](THIRD_PARTY.md).

Product names in `compatible` fields are trademarks of their owners and are
used only to describe compatibility.
