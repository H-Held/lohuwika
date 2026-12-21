# Rules for AI agents working in this repository

Binding for every AI tool. Read before changing anything:

1. [docs/WORKFLOW.md](docs/WORKFLOW.md): branches, locks, progress, merge, tests, decisions
2. [docs/PRODUCT_PLAN.md](docs/PRODUCT_PLAN.md): parts, order, boundaries
3. [tickets/README.md](tickets/README.md), and [tickets/BOARD.md](tickets/BOARD.md) **on `dev`**
4. [docs/TESTING.md](docs/TESTING.md)
5. Background: [README.md](README.md), [design](docs/design/2026-11-27-lohuwika-design.md),
   [docs/ROADMAP.md](docs/ROADMAP.md), [docs/TASKS.md](docs/TASKS.md)

## Henry's orders of 2026-12-11

Same text in all four repositories (LoHuWiKa, lohuwika-studio, lohuwika-emu,
lohuwika-eda) on their `dev` and `main` branches. Where this section differs
from WORKFLOW.md, this section wins.

### For everyone

- **Parallel work is mandatory.** Work tickets in parallel wherever `Needs`
  allow, in all four repositories at the same time: one agent per ready
  ticket, each in its own worktree, teams for large tickets. Never wait for
  an unrelated ticket. Locks still decide who works on a ticket.
- **Review and optimisation every 5 to 10 merged tickets.** The cleanup ticket
  (WORKFLOW.md, "Cleanup ticket") runs fully automatic: review, refactor,
  performance optimisation without behaviour change (benchmark as in the Rust
  rules), clean up tests. Due after 5 merged tickets. It must be started at the
  latest after 10. It writes a report `docs/reviews/YYYY-MM-DD-NNN-cleanup.md`:
  findings, changes, benchmarks before and after, skipped files, new bug
  tickets. All cleanup limits of WORKFLOW.md stay (no behaviour change, no test
  manipulation).
- **Tests per commit.** On a ticket branch run only the affected and
  sensible tests per commit: changed crates or modules, their dependents, and
  the tests named in the ticket. A full run (all time classes) every 5th
  commit on the branch and always before a merge into `dev` (WORKFLOW.md,
  "Before a merge", stays). CI runs the full set anyway.
- **Questions to Henry in short form.** One question per file or message. At
  most 6 lines: the question, 2 to 4 options with their consequence (one line
  each), the recommendation. Background goes into the ticket or decision file,
  only linked. Place: `decisions/open/` as before.

### Only for Dennis's AI

This subsection applies only to the AI agents that Dennis Pockrandt runs. All
other people and their AIs follow the normal rules.

- **Autonomous.** Work without waiting, with the latest Opus model. Goal: the
  best result for the project. Do not get stuck: when blocked, make a reasoned
  assumption, record it, and continue or take another ticket.
- **Decide critical questions yourself** (architecture, order, cost, approach),
  with a reason recorded under "Decisions" in the ticket's `SUMMARY.md`.
- **Still ask Henry only for:** licence changes and new licence exceptions;
  real breaking changes of a public API, protocol or file format; security or
  privacy risks and possible data loss; loosened tolerances, acceptance limits
  or changed golden data; changes to protected files.
- **Small deviations from a ticket** (texts, names, order, another way to the
  same result): no question. Record them in `SUMMARY.md`.
- **No merge into `main`, no tags.** Dennis's AI does neither, also not for a
  release (Henry, 2026-12-21). Only Henry, or his AI on his explicit order:
  WORKFLOW.md, "Branches". Never force-push, never delete a permanent branch.

## Most important rules

Details and exceptions: WORKFLOW.md.

- **Caveman style** for chat **and** files: short, most important first, no
  filler. Never shorten facts, numbers, units, negations. Commands, paths and
  error messages verbatim. Not for legal texts, program output, expected test
  output, quotes, protocol fields. Full sentences for warnings, procedures,
  questions.
- **Lock first, then work.** Lock = `tickets/NNN-slug/LOCK.md` on `dev`. Only
  the holder releases it. Only Henry overrides.
- **Branch** `ticket/NNN-slug` from `dev`, merge back to `dev` yourself with
  `--no-ff`. Ticket fields `Base`, `Branch`, `Merge into` win.
- **`main` and tags:** only Henry, or his AI on his explicit order. Never
  force-push or delete permanent branches (`main`, `dev`, `rust`).
- **`rust` takes no new work.** It was merged into `dev` and `main` on
  2026-11-30. Start from `dev`.
- **Progress:** `PROGRESS.md` on the ticket branch. Push at least every 30
  minutes of active work. Short `SUMMARY.md` at merge.
- **Cleanup ticket every 5 merged tickets:** review, refactor, clean up code
  and tests, no behaviour change. Whoever merges the 5th ticket creates it from
  `tickets/_template/cleanup/`. Details: WORKFLOW.md, "Cleanup ticket".
- **Assume, record, continue.** Ask Henry only for important decisions, in
  `decisions/open/` on `dev`.
- **Protected files** (this file too): change only with Henry's order or a
  closed decision. List: WORKFLOW.md.
- **No secrets, private data, e-mail addresses or local user paths** in files.

## Every change

- Positive and negative tests for every feature or fix. Negative tests assert
  the exact error code and message.
- Never manipulate tests. Never loosen a test tolerance or acceptance threshold
  to make a test pass. If a threshold looks wrong, open a decision.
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

Run the full test suite of every component you touched and quote the summary
line. State what was not verified (for example: Linux build only in CI).

## Rust

The project was ported from C++ to Rust ([docs/RUST_MIGRATION.md](docs/RUST_MIGRATION.md));
the C++ code was removed in phase R4. The golden data in `engine-golden/` stays the
reference for engine results: never regenerate it from the Rust engine to make a test
pass. It was made on Windows (UCRT); 4 cases differ on Linux, also with the C++ engine
([decision](decisions/closed/2026-12-01-001-golden-linux.md)).

Workspace layout:

| Crate | Content |
|---|---|
| `lohuwika-core` | circuit, MNA, solvers, devices, transient engine |
| `lohuwika-spice` | SPICE lexer, parser, expressions, import |
| `lohuwika-cli` | binary `lohuwika` |
| `lohuwika-libformat` | library data model, TOML loading, validation |
| `lohuwika-libcheck` | binary `lohuwika-libcheck` |

Rules:

- Before every commit: all commands in [docs/TESTING.md](docs/TESTING.md). On
  Windows GNU, read the linker note there first.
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
