# 266 - Summary

- Result: `lohuwika import asc` adds no default model that an included file defines and warns about an included
  file it cannot read. Names like `3p3` stay, text after `;` is a comment, and `4K7` works in `TEXT` elements,
  parameters of `X`, `.model` and `.subckt`. Docs: `docs/api/import-asc.md`.
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/266-asc-import-wrong-text/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | own walk over the included files in `asc/models.rs`, not the reader of `lohuwika run` | `.lib <file>` inside a file is an include for LTspice, but the start of a section for the run. With the reader the default model would win silently. Now the run names the missing model |
| 2026-12-23 | a model inside of a `.subckt` does not count | the engine knows it only there too |
| 2026-12-23 | default models stand before the other directives | the last definition applies, so a file that is there only later still wins |
| 2026-12-23 | names are the argument of `V()`, `I()`, `Ic()` and similar, a word before `=`, text in quotes, nets and model names of element lines | no number stands there |
| 2026-12-23 | `E` and `G` with `POLY` are copied unchanged | nets stand between the numbers, and `lohuwika run` refuses the form |
| 2026-12-23 | the ohm sign goes only at a number or alone | before, it was also cut out of names |

## Rejected approaches

- read the netlist with `read_spice_text` to find the models: see the first decision.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-spice`, fast tests | 280 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --test import_asc --test test_pairs --test site --test docs_commands --test examples` | 50 passed; 0 failed (`import_asc`: 21, C1 to C5 are `asc266_*`) |
| `import_asc` with the old `asc/` sources | 16 passed; 5 failed: all five `asc266_*` tests, as wanted |
| `names_stay` without the rule for `V()`, `elements_by_kind` without the rule for element lines | both fail, as wanted |
| 7 schematics of the review (`dinc`, `b`, `net3p3`, `comment`, `dirR`, `model`, `xpar`), import and run | all run; `dinc` 0.178591 V, `b` 3.6 V, `net3p3` 3.3 V |
| clippy, whole workspace; `cargo fmt --all --check` | clean |
| full local run after the merge of `dev` | 2577 passed 0 failed 17 ignored (batch of 099 019 229 266 275) |

## Test changes

None, only new tests.

## Not verified, open points

- Not compared with LTspice: it is not available here.
- The area factor of a `Q` element (`Q1 c b e NPN 4K7`) is not translated. It cannot be told from a net or model name without the models.
- A comment after `;` in a `SYMATTR` value stays in the netlist. The ticket names only directives.
- `lohuwika run` does not follow `.lib <file>` inside an included file. This is documented; a ticket is possible.
