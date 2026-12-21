# 038 - Fuse parts: blade, glass, SMD; time-current curve, heat, blowing

- Status: blocked
- Difficulty: hard (many families, own thermal element model, no datasheet copies allowed)
- Task: none
- Requested by: Henry
- Locked by: none
- Base: dev
- Branch: ticket/038-fuse-parts
- Merge into: dev
- Needs: 229: state machines in the engine (fuse states intact / blown); LoHuWiKa#037: board temperature at the fuse pads (R4)
- Related: LoHuWiKa#037, LoHuWiKa#039, LoHuWiKa#010
- Decision: none
- Version impact: Y

## Goal

Fuses as selectable library parts, in circuit simulation and in the PCB
thermal model. A fuse does not blow sharp at rated current. It follows its
time-current curve (I²t), and heat around it makes it blow earlier.

## Requirements

- R1: Library parts (ids `generic_*`), families and sizes:
  - blade fuse (ISO 8820-3 types): `generic_fuse_blade_micro2`, `_mini`, `_regular`, `_maxi`
  - glass or ceramic cartridge: `generic_fuse_cart_5x20_fast`, `_5x20_slow`, `_6p3x32_fast`, `_6p3x32_slow`
  - SMD: `generic_fuse_smd_0402`, `_0603`, `_1206`, `_2410`, fast and slow
  Parameter `rating_a` (nominal current). Allowed ratings per family as list
  in the part file.
- R2: Model: element with cold resistance `R0` (per family and rating, part
  file), tempco of the element, thermal mass `C_th` and resistance to
  surroundings `R_th`. Element temperature from `I²·R(T)`. Blows when element
  reaches melt temperature, or by I²t value for short pulses. Parameters fit
  the family curve shape (fast or slow).
- R3: Curve check: each part file contains test points (multiple of
  `rating_a` → time window to blow). Defaults from public standard limits per
  family (ISO 8820-3 for blade, IEC 60127-2 for 5×20 mm cartridge; others
  assumed, marked). Own fitted values, no copied datasheet figures or text
  (AGENTS.md).
- R4: Ambient: element sees the local board temperature (from LoHuWiKa#037 at
  the fuse pads, or a fixed `t_ambient` in circuit mode). Hotter = blows
  earlier.
- R5: Blown state: open (resistance 1 GΩ, assumed), event in log
  `fuse <ref> blew at t = <s> s, I = <A> A, T_element = <°C> °C`. No reset
  during a run.
- R6: Selectable: listed by `lohuwika-libcheck` and in the library index, so
  studio and the MCP tools can offer them.
- R7: `lohuwika-libcheck check --datasheet-points <csv> <part.toml>` for a user
  part: fit `R_th`, `C_th` to the user's own measured or datasheet points
  (columns `multiple_in,t_blow_s`; user supplies them, not in the repository).
  Prints the fitted values, the part file stays unchanged.

## Edge cases and errors

- Rating not in list: `error E0920: rating <a> A not available for '<id>'; allowed: <list>`, exit 1.
- Curve test point fails after fit: `error E0921: '<id>' <rating> A misses curve point <k>×I_N: blew at <t> s, allowed <t_min> to <t_max> s`.
- Negative or zero rating: `error E0922: rating must be > 0`.

## Affected areas

- `library/` (new part files), `crates/lohuwika-libformat/`, `crates/lohuwika-core/` (fuse device), `crates/lohuwika-libcheck/`, `THIRD_PARTY.md` if data sources are listed, `CHANGELOG.md`.

## Out of scope

- Arc after blowing, ageing, resettable PTC fuses (own ticket if needed). Studio UI.

## Decisions and assumptions

- 2026-12-08: Henry: all common families selectable: blade, glass small and long, larger types, SMD.
- (assumed) Standard limit values are facts, not copyrighted figures. Values typed in by hand with source name only.
- 2026-12-21: `Needs` 037 added: R4 reads the board temperature from it.
- 2026-12-21: command for `--datasheet-points` and CSV columns (assumed).
- 2026-12-21: open for Henry: 24 A does not fit R1 of 038 (standard ratings are 20, 25, 30 A; E0920 would refuse it). Proposal: 25 A and 300 A in `edge`: 1.2, 1.33, 1.5 × I_N after 0, 1, 2 blows. With 200 A it is 0.8, 0.89, 1.0 on average, and a blade fuse does not open below 1.1 × I_N within 100 h (manufacturer data), so the cascade can stop.
