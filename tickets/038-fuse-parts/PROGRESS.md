# 038 - Progress

Updated: 2026-12-30 14:10 UTC

## State

Parts, format, checks, log line, fit and docs are written. Tests of both crates pass.

## Next step

Clippy, merge of dev, full run, CI, SUMMARY, merge.

## Decisions and assumptions

- 2026-12-30: the fuse is a library part with signals and a state machine, not a new device in the core. Every analysis
  and option of parts works with it. Prototype against the closed solution: time to blow within 0.1 %.
- 2026-12-30: `[[fuse.ratings]]` holds one row per rating; the row of `rating_a` sets the parameters of the instance.
- 2026-12-30: libcheck uses the closed solution of the element, engine tests check that both agree.
- 2026-12-30: limits come from public datasheets that quote the standards; the standards were not bought. Micro2, SMD and
  own limits are marked `assumed`.
- 2026-12-30: R6 needs a list, none existed: `lohuwika-libcheck list`.
- 2026-12-30: R4 from 037: `.stim ... pwl` reads the table of `layout thermal --csv`.
- 2026-12-30: netlists of the checks are in `crates/lohuwika-cli/tests/fuse.rs`, not in fixtures of the core: the core
  does not know library parts.

## Rejected approaches

- Device in `lohuwika-core`: second way for ambient, results, state and netlist, no gain.

## Tests

| Command | Result (summary line) |
|---|---|
| `lohuwika library-test library` | 163 passed, 0 failed |

## Test changes

TC-038-1, TC-038-2: number of codes, folder of the fixtures. See docs/TEST_CHANGES.md.

## Open problems

None.
