# Oracle data of the physics invariant tests (LoHuWiKa#211)

Protected files: change only with Henry's decision
([TESTING.md](../../../../docs/TESTING.md#oracle-data)). Tests: `../invariants.rs`, `../mms.rs`.
Reader, probes and checkers: `../support/invariant.rs`.

| File | Content |
|---|---|
| `limits.txt` | Every limit, `key = value`, derivation in comments |
| `circuits/*.ckt` | Circuit, solver settings, formula parameters |

## Circuits

| Circuit | Requirement | Devices |
|---|---|---|
| `rlc` | R1, R2 | V, R, L, C |
| `diode_bridge` | R1, R2 | V, R, C, 4 D |
| `mos_switch` | R1, R2 | V, R, C, NMOS |
| `ideal_switch` | R1, R2, switch event | V, R, C, voltage switch |
| `transformer` | R1, R2 | V, R, coupled windings |
| `opamp` | R1, R2 | V, R, library part `generic_opamp` |
| `lc` | R3 | L, C |
| `ladder` | R4, R5 | V, I, R, L, C |
| `rc_step`, `rlc_step` | R6 | V, R, C; V, R, L, C |
| `mms_rc` | R7 | R, C, source from the test |

## Covered devices

Current into the device at each terminal, from the solver, never from a device model:

| Device | Current from | Device cut set in KCL |
|---|---|---|
| R, C, I, D, NMOS, PMOS, voltage switch | 0 V meter at every terminal | yes |
| V, L, coupled windings (one device per winding) | own branch current | yes, trivial: one current for both ends |
| Library part `generic_opamp` | 0 V source at every pin | no |

PMOS and I are readable, but no R1/R2 circuit uses them.

**Not covered:** `generic_opamp` uses global ground inside. The current from there to ground is
not observable. So in `opamp` KCL is not checked at ground and not over the pins of the part.
All other nodes are checked. Tellegen is complete: a ground terminal has potential 0 and adds
no power.

**Rounding (LoHuWiKa#245):** the KCL limit has the term `4 · eps · Gv`, Gv = largest G · |v| of the
whole circuit at that time point (`kcl_rounding` in `limits.txt`). G comes from R and C only;
diodes, transistors and switches would only make the limit looser. In the 1e-14 s step after a
switch event the term is 4.6e-7 A in `ideal_switch`: a wrong sign of a smaller current is not found
there (4 currents of 2.4 nA at this one time point). At all other time points of `diode_bridge`
and `ideal_switch` every current above 1 nA is checked.

## Netlist format

One element per line, `#` starts a comment, SI units, net `0` is ground.

| Line | Meaning |
|---|---|
| `option <key> <value>` | `method` (`trap`, `be`), `stop`, `max_step`, `reltol`, `abstol`, `adaptive`, `operating_point` |
| `ic <net> <volts>` | Start voltage |
| `param <key> <value>` | Formula parameter |
| `R`, `C`, `L` `<name> <a> <b> <value>` | Linear element |
| `T <name> <a1> <b1> <l1> <a2> <b2> <l2> <k>` | Coupled windings |
| `V`, `I` `<name> <a> <b> <wave>` | Source. `I`: from a through the source to b |
| `D <name> <anode> <cathode> <is> <vt>` | Diode |
| `M <name> <d> <g> <s> nmos\|pmos <k> <vth> <lambda>` | MOSFET |
| `S <name> <a> <b> <cp> <cn> <ron> <roff> <threshold> <hysteresis> on\|off` | Voltage switch |
| `X <name> <part> <pin>=<net> ...` | Library part, pins in part order |

`<wave>`: `dc <v>`, `sin <offset> <amp> <freq>`,
`pulse <low> <high> <delay> <rise> <fall> <on> <period>`.

The engine has no `vntol`: `abstol` covers voltages too.

## R6: step range

The order is only visible in the asymptotic range. Largest step: h / tau = 0.1 (`rc_step`),
omega0 h = 0.079 (`rlc_step`). At omega0 h = 0.32 the next error term still moves the observed
order by 0.3.
