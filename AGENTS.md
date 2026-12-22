# Rules for AI agents working in this repository

Binding for every AI tool. [docs/WORKFLOW.md](docs/WORKFLOW.md) holds the rules
shared by all four repositories: style, branches, locks, parallel work, progress,
merge, decisions, tests, protected files. Read it completely before changing
anything. This file holds only what is special here.

| When | Read |
|---|---|
| Take a ticket | [tickets/BOARD.md](tickets/BOARD.md) **on `dev`**, then `rd.md` and `eval.md` of the ticket |
| Create, move or archive a ticket | [tickets/README.md](tickets/README.md) |
| Run or write tests | [docs/TESTING.md](docs/TESTING.md) |
| Scope, order or boundaries of a part | [docs/PRODUCT_PLAN.md](docs/PRODUCT_PLAN.md) |
| Background | [README.md](README.md), [design](docs/design/2026-11-27-lohuwika-design.md), [docs/ROADMAP.md](docs/ROADMAP.md), [docs/TASKS.md](docs/TASKS.md) |

Firmware co-simulation endpoints live in the separate repository lohuwika-emu
(GPL). Only the protocol specification and the engine side belong here.

## Hard limits

Details: WORKFLOW.md.

- **Lock first, then work.** Lock = `tickets/NNN-slug/LOCK.md` on `dev`.
- **`main` and tags:** only Henry, or his AI on his explicit order.
- **Never** force-push or delete a permanent branch (`main`, `dev`, `rust`).
- **Protected files** (this file too): change only with Henry's order or a closed
  decision.
- **Never manipulate tests.** Never loosen a tolerance or limit to make a test
  pass. If one looks wrong, open a decision.
- **No secrets, private data, e-mail addresses or local user paths** in files.

## Every change

- Positive and negative tests for every feature or fix. Negative tests assert
  the exact error code and message.
- No material we may not redistribute: no vendor SPICE models, no copied
  datasheet text or figures, no GPL/LGPL/AGPL code or dependencies (LGPL only
  as optional, dynamically linked, documented in THIRD_PARTY.md).
- Part ids are `generic_*`; real part numbers only in `compatible`.
- English for code, comments, docs and commit messages.
- Commits: `area: summary` (areas: engine, library, studio, docs, ci, repo,
  tickets), signed off with `git commit -s`.
- Update the status of the task in docs/TASKS.md in the same merge. Add an entry
  with version impact to CHANGELOG.md.

## Verification before claiming success

Before you report a ticket as done: run the full test suite of every component
you touched and quote the summary line. State what was not verified (for example:
Linux build only in CI).

## Rust

The project was ported from C++ to Rust ([docs/RUST_MIGRATION.md](docs/RUST_MIGRATION.md));
the C++ code was removed in phase R4. The golden data in `engine-golden/` stays the
reference for engine results: never regenerate it from the Rust engine to make a test
pass. Platforms and tolerance: [engine-golden](engine-golden/README.md#platform).

Workspace layout:

| Crate | Content |
|---|---|
| `lohuwika-core` | circuit, MNA, solvers, devices, transient engine |
| `lohuwika-spice` | SPICE lexer, parser, expressions, import |
| `lohuwika-cli` | binary `lohuwika` |
| `lohuwika-libformat` | library data model, TOML loading, validation |
| `lohuwika-libcheck` | binary `lohuwika-libcheck` |
| `lohuwika-math` | own `f64` maths, same result bits on every system |
| `lohuwika-cosim` | co-simulation with firmware endpoints, engine side |
| `lohuwika-layout` | layout analysis of KiCad 10 boards |
| `lohuwika-route` | autorouter for KiCad 10 boards |
| `lohuwika-trace` | trace log of tool calls |

Rules:

- Before every commit: format, lint and licence commands of
  [docs/TESTING.md](docs/TESTING.md), and the tests that WORKFLOW.md, "When to run
  what", asks for. On Windows GNU, read the linker note there first.
- No `unsafe` outside clearly marked modules (solver kernels, C ABI); each
  `unsafe` block has a `// SAFETY:` comment.
- No panics on user input: parsers return errors with the stable diagnostic
  codes (`E0001`...), never `unwrap()` on data from files or the network.
- Errors carry file, line and column; every code has an `explain` text and a
  negative test.
- Numerics: no change of floating-point evaluation order in hot paths without
  comparing against the golden data; tolerances come from the original tests.
- Performance claims need a benchmark (median of at least 5 runs, release
  build, same machine as the reference) recorded in `SUMMARY.md`.
- Public API: documented with rustdoc examples that run as doc tests; the C
  ABI and JSON-RPC API follow [docs/VERSIONING.md](docs/VERSIONING.md).
- Dependencies: only licences allowed in `deny.toml`; each new crate is added
  to THIRD_PARTY.md with its licence.
