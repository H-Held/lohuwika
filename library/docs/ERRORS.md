# Diagnostic codes of lohuwika-libcheck

Every diagnostic has a stable code. Codes starting with `E` are errors (the
file must be fixed; exit code 1), codes starting with `W` are warnings (exit
code 0 unless `--deny-warnings` is given). Codes are never reused for another
meaning; a retired code stays documented.

Long explanations with a wrong and a corrected example are in
[errors/](errors/) and are built into the tool:
`lohuwika-libcheck explain E0004`. `lohuwika-libcheck codes --format=json` lists
all codes for programs.

| Code | Severity | Meaning |
|---|---|---|
| [E0001](errors/E0001.md) | error | TOML syntax error |
| [E0002](errors/E0002.md) | error | file cannot be read |
| [E0003](errors/E0003.md) | error | missing or unsupported format_version |
| [E0004](errors/E0004.md) | error | unknown or misplaced key |
| [E0005](errors/E0005.md) | error | missing required key |
| [E0006](errors/E0006.md) | error | wrong value type |
| [E0007](errors/E0007.md) | error | value is not one of the allowed words |
| [E0010](errors/E0010.md) | error | invalid part id |
| [E0011](errors/E0011.md) | error | duplicate part id |
| [E0012](errors/E0012.md) | error | invalid name |
| [E0013](errors/E0013.md) | error | duplicate name |
| [E0014](errors/E0014.md) | error | invalid version or version requirement |
| [E0020](errors/E0020.md) | error | incomplete source |
| [E0021](errors/E0021.md) | error | licence not accepted |
| [E0022](errors/E0022.md) | error | quality level requirements not met |
| [E0030](errors/E0030.md) | error | unknown unit |
| [E0031](errors/E0031.md) | error | unit mismatch |
| [E0032](errors/E0032.md) | error | malformed quantity |
| [E0033](errors/E0033.md) | error | value out of range |
| [E0034](errors/E0034.md) | error | minimum greater than maximum |
| [E0035](errors/E0035.md) | error | invalid tolerance |
| [E0040](errors/E0040.md) | error | unknown pin or node |
| [W0041](errors/W0041.md) | warning | pin not used by the model |
| [E0042](errors/E0042.md) | error | wrong number of nodes or unconnected pin |
| [E0050](errors/E0050.md) | error | parameter is not adjustable |
| [E0060](errors/E0060.md) | error | unknown feature |
| [E0061](errors/E0061.md) | error | feature dependency cycle |
| [E0070](errors/E0070.md) | error | unknown element parameter |
| [E0071](errors/E0071.md) | error | missing element parameter |
| [E0072](errors/E0072.md) | error | conflicting or missing alternative keys |
| [E0073](errors/E0073.md) | error | unknown part |
| [E0074](errors/E0074.md) | error | part contains itself |
| [E0075](errors/E0075.md) | error | unknown instance parameter |
| [E0080](errors/E0080.md) | error | expression syntax error |
| [E0081](errors/E0081.md) | error | unknown name in expression |
| [E0082](errors/E0082.md) | error | unknown function or wrong argument count |
| [W0083](errors/W0083.md) | warning | ambiguous SPICE suffix M |
| [E0090](errors/E0090.md) | error | data file not found |
| [E0091](errors/E0091.md) | error | malformed CSV file |
| [E0092](errors/E0092.md) | error | x axis not strictly increasing |
| [E0093](errors/E0093.md) | error | CSV column not found |
| [E0094](errors/E0094.md) | error | unknown curve |
| [E0095](errors/E0095.md) | error | data file path not allowed |
| [W0096](errors/W0096.md) | warning | curve file without source |
| [E0100](errors/E0100.md) | error | unknown state |
| [E0101](errors/E0101.md) | error | unreachable state |
| [W0102](errors/W0102.md) | warning | state without way out |
| [E0103](errors/E0103.md) | error | unknown branch in state values |
| [W0110](errors/W0110.md) | warning | part has no reference tests |
| [E0111](errors/E0111.md) | error | expectation without tolerance |
| [E0112](errors/E0112.md) | error | expectation outside the analysis range |
| [E0113](errors/E0113.md) | error | unknown stimulus |
| [W0120](errors/W0120.md) | warning | pattern matches no file |
| [E0121](errors/E0121.md) | error | dependency not found |
| [E0122](errors/E0122.md) | error | dependency version not satisfied |
| [E0123](errors/E0123.md) | error | merge conflict |
| [W0124](errors/W0124.md) | warning | identical part defined twice |
| [E0125](errors/E0125.md) | error | invalid override |
| [E0126](errors/E0126.md) | error | dependency cycle |
| [E0206](errors/E0206.md) | error | reference test cannot run or failed |
| [E0260](errors/E0260.md) | error | time does not increase |
| [E0261](errors/E0261.md) | error | unknown unit in a measurement file |
| [E0262](errors/E0262.md) | error | row with a wrong number of fields |
| [E0263](errors/E0263.md) | error | value is no finite number |
| [E0264](errors/E0264.md) | error | measurement file not found |
| [E0265](errors/E0265.md) | error | unit does not fit the drive |
| [E0266](errors/E0266.md) | error | random stimulus without seed |
| [E0267](errors/E0267.md) | error | unknown drive |
| [E0268](errors/E0268.md) | error | unknown stimulus mode |
| [E0269](errors/E0269.md) | error | times of a stimulus do not increase |
| [E0270](errors/E0270.md) | error | wrong arguments of a stimulus |
| [E0271](errors/E0271.md) | error | stimulus for an unknown instance |
| [E0272](errors/E0272.md) | error | two stimuli for one drive |
| [E0273](errors/E0273.md) | error | malformed measurement file |
| [E0501](errors/E0501.md) | error | charge element without q |
| [E0920](errors/E0920.md) | error | fuse rating not available |
| [E0921](errors/E0921.md) | error | fuse misses its time-current curve |
| [E0922](errors/E0922.md) | error | fuse rating not above zero |
| [E1370](errors/E1370.md) | error | inductance rises with current |
| [E1371](errors/E1371.md) | error | invalid coupling factor or windings |
| [E1372](errors/E1372.md) | error | spiral outer diameter not above inner |
| [E1471](errors/E1471.md) | error | limit without min and max |
| [E1472](errors/E1472.md) | error | limit with min above max |

Code ranges: E0001-E0007 file and key structure; E0010-E0014 identity and
versions; E0020-E0022 provenance and licence; E0030-E0035 units and values;
E0040-E0042 pins and nodes; E0050 parameters; E0060-E0061 features;
E0070-E0075 elements and part references; E0080-W0083 expressions;
E0090-W0096 data files; E0100-E0103 state machines; W0110-E0113 reference
tests; W0120-E0126 libraries and merging; E0206 reference
tests that cannot run or failed, also from `lohuwika library-test`; E0260-E0273 stimuli and
measurement files (`stim`, `.stim`, LoHuWiKa#012; E0264, E0271 and E0272 come
only from `lohuwika`); E0501 charge elements (LoHuWiKa#216); E0920-E0922 fuses (`[fuse]`, LoHuWiKa#038); E1370-E1372 inductor data (`[inductor]`, LoHuWiKa#109);
E1471-E1472 limits (`[[limits]]`, LoHuWiKa#177).

## Adding a code

1. Add it to the table `CODES` in `crates/lohuwika-libformat/src/diag.rs` (next
   free number in its range).
2. Write `docs/errors/<CODE>.md` with the sections `## Wrong` and `## Correct`
   (the `selftest_passes` test of `lohuwika-libcheck` fails otherwise).
3. Add a negative test `tests/invalid/<CODE>_<what>.toml` with a matching
   `.expected` file (the `every_code_has_negative_test` test fails otherwise).
   Fixtures of E0260-E0273 are next to the tests of the programs:
   `crates/lohuwika-libcheck/tests/fixtures/stimulus/` and
   `crates/lohuwika-cli/tests/data/stimulus_codes/`.
4. Add the row to this table and mention the code in SPEC.md.
