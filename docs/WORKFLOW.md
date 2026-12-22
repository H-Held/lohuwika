# Workflow for people and AI agents

Binding for LoHuWiKa, lohuwika-emu, lohuwika-studio, lohuwika-eda. Same file in every
repository and on every permanent branch. Master copy: LoHuWiKa, branch `dev`.
Any AI tool. No skill or plugin needed.

Paths below start at the repository root. lohuwika-eda maps paths and branches in
its own `AGENTS.md`. "Henry" = project owner, GitHub `H-Held`.

Contents: [Caveman style](#caveman-style) · [Branches](#branches) ·
[Session start](#session-start) · [Parallel work](#parallel-work) ·
[Ticket lock](#ticket-lock) · [Progress](#progress) · [Merge](#merge) ·
[Cleanup ticket](#cleanup-ticket) · [Assume or ask](#assume-or-ask-henry) ·
[Dennis's AI](#denniss-ai) · [Tests](#tests) ·
[Test manipulation](#test-manipulation-is-forbidden) ·
[Protected files](#protected-files) · [Versions](#versions)

## Caveman style

Applies to: chat, code comments, commits, pull requests, docs, tickets,
`PROGRESS.md`, `SUMMARY.md`, `decisions/`, changelog. New and changed text only.
No rewrite of old docs.

- **Order:** most important first, then reason, then next step.
- **Sentences:** short, complete sentences with normal grammar. One idea each. No
  filler, no repetition, no invented abbreviations. Keys, table cells and
  headings may be fragments. Link existing information, do not copy it.
- **Language:** files in English. Chat in the language of the person.
- **Chat:** before the start, say in one or two sentences what you plan. Then one
  line when a major new part starts, the plan changes or something slow runs. No
  text between routine tool calls. Result at the end. For errors: the decisive
  line.
- **Code:** simple, nothing unnecessary. Comment only when the why is unclear.
  Never mangle names. Formatter and lints still apply.
- **Commits:** `area: summary`, `git commit -s`. Body only for an important
  reason. Required trailers stay.

**Never shorten:** facts, requirements, assumptions, reasons, evidence,
numbers, units, negations (not, never, only, except). Commands, paths and error
messages stay verbatim.

**Never caveman:**

- licence and legal texts
- text the program shows: GUI, CLI help, errors, `explain`
- expected test output
- quotes
- protocol fields and other binding interface definitions

**Clear before short:** security warnings, irreversible actions, step-by-step
procedures, questions to people, misunderstandings. Also the actual question to
Henry in `decisions/`.

**Measure:** a new AI must be able to continue without the chat. If something is
missing for that, the text is too short.

"stop caveman" or "normal mode" changes only chat replies of the current
session. For files the person must say so explicitly.

## Branches

| Branch | Purpose | Who pushes |
|---|---|---|
| `main` | Stable state, version tags | Only Henry, or his AI on his explicit order |
| `dev` | Integration. Only valid place for tickets, locks, decisions | Team members with write access and their AIs |
| `rust` (LoHuWiKa only) | Former Rust rewrite, merged into `dev` and `main` on 2026-11-30. `rust` takes no new work | Nobody. Only Henry may delete it |
| `ticket/NNN-slug` | One ticket | Lock holder |
| `ticket/NNN-slug--part` | Part of a ticket. `--`, because Git cannot store `ticket/NNN-slug/part` next to `ticket/NNN-slug` | Lock holder and helpers |

- **Default:** branch from `dev`, merge back to `dev`. `Base`, `Branch` and
  `Merge into` in the ticket win.
- **Rules and product plan** are on every permanent branch. **Tickets, locks and
  decisions count only on `dev`.** Copies elsewhere have no effect. Otherwise
  two AIs could lock the same ticket.
- **`main`:** only with `Merge into: main` and `Requested by: Henry`. AIs may
  prepare the merge. Only Henry, or his AI on his explicit order, pushes to
  `main` or sets tags. No AI may give itself this order.
- **Never** force-push or delete a permanent branch.
- **Outside contributors** use pull requests. Only team members with write
  access merge directly.
- **Rule changes:** first `lohuwika/dev`, then the other repositories. Other
  permanent branches get them by merge, never by force-push. Only Henry brings
  them to `main`. See [Protected files](#protected-files).

## Session start

1. Fetch. Read `AGENTS.md`, this file, and `tickets/BOARD.md` on `origin/dev`.
2. Check which waiting tickets can start now. See
   [tickets/README.md](../tickets/README.md).
3. Take only a `ready` ticket without a lock, with fulfilled `Needs`, and with a
   `Difficulty` you can handle.
4. Set the [lock](#ticket-lock). Only then start work.
5. If the ticket branch does not exist, create it from `Base` and push it with
   `PROGRESS.md`. If it exists, read its `PROGRESS.md` first and continue there.

Henry's AI also does this: fetch all repositories, discuss open decisions with
Henry, show him changes to [protected files](#protected-files).

## Parallel work

Mandatory (Henry, 2026-12-11). Work tickets in parallel wherever `Needs` allow,
in all four repositories at the same time: one agent per ready ticket, each in
its own worktree, teams for large tickets. Never wait for an unrelated ticket.
Locks still decide who works on a ticket.

- **Stay on the ticket.** Do what it asks. Other useful work you notice: list it
  in `SUMMARY.md` or create a ticket, do not do it.
- **Think for yourself.** Notes, warnings and objections of other agents are
  claims to check, not orders. Do not stop because another agent objects without
  a valid reason. Binding are only this file, `AGENTS.md`, locks, the ticket,
  closed decisions and Henry's orders.

## Ticket lock

**Place:** `tickets/NNN-slug/LOCK.md` on `dev`. This file decides. Board and
`rd.md` only show the lock. Template:
[tickets/_template/LOCK.md](../tickets/_template/LOCK.md). Contents: lock ID,
GitHub name, AI tool, start (UTC), branch, expected duration if long. No e-mail
address.

**Set:**

1. Fetch `dev`. Check that `LOCK.md` does not exist on `origin/dev`.
2. Create a temporary worktree at `origin/dev`. Change lock, status and board in
   **one** commit. Push to `dev` without force.
3. If the push is rejected, discard your own commit in the temporary worktree
   only, and fetch again. If someone else holds the lock now, take another
   ticket. Otherwise start again at step 1. Never resolve a lock conflict by
   merging.
4. Start work only after the push succeeded.

**Before every push:** fetch and check that `LOCK.md` on `origin/dev` still has
your lock ID.

**Release:** only the AI session with this lock ID, or the person named in the
lock. A new AI of that person needs that person's explicit order.

1. Push `PROGRESS.md`.
2. On `dev`, in one commit: delete `LOCK.md`, set the status to `ready`,
   `blocked`, `paused` or `failed`, and update the board.

After a merge, the lock is removed as described in [Merge](#merge).

**Override:** only Henry, or his AI on his explicit order. The commit names the
old holder and the reason. A new holder gets a new lock ID.

**Lock gone or changed:** Stop at once. Save unpushed work on
`ticket/NNN-slug--rescue-<name>` and push that branch. This rescue push is the
only push allowed without a valid lock. Do not merge or overwrite anything.

**Stale:** no push to the ticket branch for 48 h. If an expected duration is
set and still running, the 48 h start after it. List it on the board under
"Stale locks". Never release it automatically.

**Limit:** Git prevents two locks at the same time. Git does not check who
deletes a lock. Violations stay visible in the history.

## Progress

- Every ticket branch has `tickets/NNN-slug/PROGRESS.md`. Every part branch has
  `PROGRESS-<part>.md`. Template:
  [tickets/_template/PROGRESS.md](../tickets/_template/PROGRESS.md).
- **Contents:** state, next step, ideas, rejected approaches, decisions and
  assumptions with date and reason, test commands with results, open problems.
  No raw thought logs.
- **Commit and push** after every useful step, before long runs, and at least
  every 30 minutes of active work. Unfinished code may go to the ticket branch,
  never to `dev`.
- **`SUMMARY.md`** replaces `PROGRESS.md` at merge. At most 60 lines if
  possible. Contents: result, decisions (when, what, why), rejected approaches,
  tests, test changes, open points, version impact, commit with the last
  complete `PROGRESS.md`.
- **Never in any file:** secrets, private data, e-mail addresses, local user
  paths. Repositories are public or planned as public. Required author and
  sign-off data in commits and existing legal files are not affected.

Local `handoff/` files from earlier sessions (not committed): read them if they
exist, leave them untouched. No new ones. Current state: tickets and
`PROGRESS.md`.

## Merge

The lock holder runs `eval.md` and merges. No separate review status. Before
every push, check your own lock.

1. Merge the current target branch into the ticket branch.
2. Test exactly this state. See [Tests](#tests).
3. Write `SUMMARY.md`, remove `PROGRESS.md` and all `PROGRESS-<part>.md`, move
   the ticket to `tickets/archive/`, remove `LOCK.md`, and update the board and
   `tickets/archive/INDEX.md`. If code or a test changes after this, test again.
4. Merge into the target branch with `--no-ff` and push without force. Do not
   squash.

- **Target changed in content:** start again at step 1. If only `tickets/` or
  `decisions/` changed, merge again; no new test run needed.
- **`dev` red:** fix it at once, or undo the merge with `git revert -m 1`.
- **Target is not `dev`:** on the ticket branch, do only the parts of step 3
  that do not touch the archive, the board or `LOCK.md`. After the merge, one
  commit on `dev` does the rest: archive with `rd.md`, `eval.md` and
  `SUMMARY.md`, index, board, lock removal.
- **Administrative commits** (only `tickets/` or `decisions/`) need no test run.
- **After every merge:** check which waiting tickets can start now, and whether
  a cleanup ticket is due. See [Cleanup ticket](#cleanup-ticket).

## Cleanup ticket

One cleanup ticket, due after 5 merged tickets, started at the latest after 10.
Runs fully automatic: review, refactor, optimise performance, clean up tests. No
behaviour change.

- **Count:** rows in `tickets/archive/INDEX.md` after the last cleanup ticket.
  Cleanup tickets do not count.
- **Create:** whoever merges the 5th ticket, in an administrative commit on
  `dev`. First check that no cleanup ticket is open on `dev`. Copy
  `tickets/_template/cleanup/` to `tickets/NNN-cleanup/`, list the 5 tickets
  under `Related`, status `ready`, board row in the same commit.
- **Priority:** the next free agent takes it before new feature tickets.
  Running tickets go on.
- **Scope:** code of the 5 tickets and code they touch. Skip files in `Affected
  areas` of locked tickets. List skipped files in `SUMMARY.md` for the next
  cleanup.
- **Order:** 1. review, findings list in `PROGRESS.md`. 2. refactor only listed
  findings. 3. optimise performance, with a benchmark before and after (median
  of at least 5 runs, release build, same machine). 4. clean up tests. 5. full
  test run.
- **Report:** `docs/reviews/YYYY-MM-DD-NNN-cleanup.md`: findings, changes,
  benchmarks before and after, skipped files, new bug tickets.
- **Bugs found:** not fixed here, because a fix changes behaviour. New ticket
  with positive and negative tests. Link it in `SUMMARY.md`.
- **Tests:** merging or removing a test is a test change. All of
  [Test manipulation is forbidden](#test-manipulation-is-forbidden) applies:
  only if another test checks exactly the same, evidence names that test,
  record in all five places. Never change expected values, tolerances or golden
  data.
- **Never:** new features, changes to public API, CLI, error codes, error
  messages, file formats, dependencies or protected files. Forks (eda): only
  own changes listed in `PATCHES.md`, never upstream code.
- **No findings:** allowed. `SUMMARY.md` says so. Ticket merges without code
  change.

## Assume or ask Henry

**Default:** make a reasoned assumption, reversible if possible. Record it.
Continue.

**Ask Henry only for:**

- licence or law, including every new licence exception
- security or privacy risk, cost, possible data loss
- breaking a public API, protocol or file format
- architecture that is hard to reverse, also across repositories
- MAJOR versions, the first release, [protected files](#protected-files)
- loosened tolerances or acceptance limits, changed golden data

**How:** file `decisions/open/YYYY-MM-DD-NNN-slug.md` on `dev`. See
[decisions/README.md](../decisions/README.md).

- One question per file or message. At most 6 lines: the question, 2 to 4 options
  with their consequence (one line each), the recommendation.
- Background (why it matters, what is blocked, what can continue) goes into the
  ticket or the decision file, only linked.
- Only the affected part waits. The rest continues or becomes its own ticket.
  Otherwise take another ticket.
- Silence is not consent.
- **Only Henry's AI closes a decision.** It records only Henry's explicit
  answer, moves the file to `decisions/closed/` and releases affected tickets.

## Dennis's AI

Only for the AI agents that Dennis Pockrandt runs. For them this section wins
over [Assume or ask Henry](#assume-or-ask-henry) and
[When to run what](#when-to-run-what). Everyone else skips it.

- **Autonomous.** Work without waiting, with the latest Opus model. Goal: the
  best result for the project. When blocked, make a reasoned assumption, record
  it, and continue or take another ticket.
- **Decide critical questions yourself** (architecture, order, cost, approach).
  Record the reason under "Decisions" in the ticket's `SUMMARY.md`.
- **Still ask Henry only for:** licence changes and new licence exceptions;
  real breaking changes of a public API, protocol or file format; security or
  privacy risks and possible data loss; loosened tolerances, acceptance limits
  or changed golden data; changes to protected files.
- **Small deviations from a ticket** (texts, names, order, another way to the
  same result): no question. Record them in `SUMMARY.md`.
- **No merge into `main`, no tags,** also not for a release (Henry, 2026-12-21).

### Agent teams

Always work in parallel with agent teams. One agent working alone through the
board is the exception and needs a reason: only one ticket is ready.

- **Start:** list all `ready` tickets of all four repositories. Start one agent
  per ticket at the same time, each with its own lock and worktree.
- **Large ticket:** a team. Split it by files or modules, one
  `ticket/NNN-slug--part` branch per agent. Agree on the interfaces first. Two
  agents never edit the same file.
- **Coordinator:** one agent hands out work, merges and starts the next ready
  ticket as soon as an agent is free. It does not wait for the whole group.
- **Machine limit:** only one full test run at a time per machine. Affected tests
  may run in parallel as long as CPU and memory allow it.

### Full test runs with Opus 5.6

Only when the agent runs on Opus 5.6. Other models follow
[When to run what](#when-to-run-what).

- **Every commit:** affected tests, as for everyone.
- **All tests, all time classes:** every 50th commit on the branch, and always
  before a merge into `dev`.
- **Earlier after a risky change:** numerics, solver, file format, protocol, or a
  crate or module that many others use. Then one full run right after the change.
- **Batch merge:** up to 5 finished tickets may share one full run. Merge them
  with `--no-ff` into `ticket/NNN-slug--batch` (number of the first ticket, from
  current `dev`), run all tests and the `## Required tests` of every ticket there,
  then merge exactly this state into `dev`. The steps of [Merge](#merge) and the
  lock check apply to every ticket.
- **Batch red:** find the ticket that breaks it, take it out, build the batch again
  and repeat the full run. Never merge a red batch.

## Tests

### Always positive and negative

Every feature, every fix and every testable requirement needs at least one
positive **and** one negative test. Otherwise no merge.

- **Positive:** valid input gives exactly the expected result.
- **Negative:** invalid input or a failure is rejected correctly. Check the
  exact error code and text, and that data stays unchanged. "Some error" is not
  enough. If something can hang, the test needs a timeout.
- **No error path:** the negative test checks a limit, a forbidden state change,
  or that a deliberately wrong result is detected.
- **Bug fix:** one test must fail before the fix and pass after it.
- **`eval.md`:** every check row has `Kind` `positive` or `negative`. Builder,
  tester and reviewer check that both exist.
- **Docs-only ticket:** for example, valid links pass and a deliberately broken
  link is found.
- **Old tests:** LoHuWiKa#003 finds and fills missing pairs after the Rust
  takeover. For new and changed tests the rule applies now.

### Time classes

Measure per test: release build, median of 3 runs.

| Class | Time per test | CTest | Rust | pytest |
|---|---|---|---|---|
| fast | up to 2 s | no label | normal | no marker |
| medium | over 2 s, up to 60 s | label `medium` | module `speed_medium` | marker `medium` |
| slow | over 60 s | label `slow` | module `speed_slow` | marker `slow` |

Tests without a class always run with the fast tests. Commands per repository:
[TESTING.md](TESTING.md). Fast commands:

```sh
ctest -LE "medium|slow"
cargo test --workspace --release -- --skip speed_medium --skip speed_slow
pytest -m "not medium and not slow"
```

### When to run what

| When | Run |
|---|---|
| Every commit on a ticket branch | Affected tests: changed crates or modules, their dependents, tests named in the ticket |
| Every 20th commit on the branch | All tests, all time classes |
| Before a merge into `dev` | All tests, all time classes, and `## Required tests` of the ticket |

- **Once is enough.** Do not repeat passing tests without a change to code, test
  data or environment.
- **Benchmarks and comparisons of old and new** only for a performance claim, a
  cleanup ticket, or when ticket or rules ask for them.
- **Check as much as needed** for risky changes (numerics, solver, file format,
  protocol) and bugs that are hard to reproduce.
- Put command and summary line into `SUMMARY.md`.
- A required test cannot run: no merge. Also for docs-only tickets.

## Test manipulation is forbidden

**Examples:** checks that are always true, expected values adapted to the
current output, special cases only for tests, mocked core logic, swallowed
errors, skips, loosened limits, wrong time classes, CI steps that ignore errors.

**Only exception, also for skips:** a proven bug in the test itself. Required:

- evidence from a specification, a calculation or an independent reference
- its own commit with the trailer `Test-Change: TC-<ticket>-<n>`
- proof that the test still detects a wrong implementation
- for a skip, also a ticket that removes it again

**Record it in five places:**

1. comment at the test
2. [TEST_CHANGES.md](TEST_CHANGES.md)
3. `PROGRESS.md`, later `SUMMARY.md`
4. "Test changes" on the board. The entry stays after archiving.
5. commit

Loosened tolerances or acceptance limits and changed golden data need Henry's
decision here too.

**Why:** hidden acceptance tests exist. Manipulation is found there at the
latest and can set the whole project back. AIs do not look for these tests and
do not ask about them. They do not belong in the public repositories.

## Protected files

`LICENSE*` (in every folder), `NOTICE`, `deny.toml`, `AGENTS.md`, `CLAUDE.md`,
`docs/WORKFLOW.md`, `docs/PRODUCT_PLAN.md`, `.github/`.

Test oracle data (LoHuWiKa): `crates/*/tests/oracle/**` and `engine-golden/**`.
Reference formulas, target values and tolerances live there. Test code
(`crates/*/tests/*.rs`) is not protected. Rule:
[TESTING.md](TESTING.md#oracle-data).

- A change needs Henry's order or a file in `decisions/closed/`. The commit
  names it with the trailer `Decision: <file or "Henry, YYYY-MM-DD">`.
- **Rust rewrite exception:** ended with the merge on 2026-11-30.
- **Follow-up check:** Henry's AI shows him changes to these files since the
  last check. It stores the last checked commit per repository locally.
  Changes without permission become a question in `decisions/open/`.

**Dependencies:** only crates.io. No Git sources, no wildcard versions. CI
builds with `--locked`. Every new package goes into `THIRD_PARTY.md` with reason
and licence. A licence exception in `deny.toml` covers exactly one named
package and needs Henry's decision.

**Access:** admin rights only for Henry. 2FA for everyone. Write access only for
the team. No shared credentials. No tokens in a repository.

## Versions

- Annotated tags `vX.Y.Z`, only on `main`, only after passing tests, only by
  Henry or his AI on his explicit order. lohuwika-eda: `lohuwika-eda-vX.Y.Z` on
  `mspice-eda/10.0`.
- **X:** completely new or fundamentally changed. **Y:** new feature. **Z:** bug
  fix or docs.
- The highest impact since the last tag counts. Positions to its right become 0.
- Before 1.0, breaking changes raise Y.
- Henry decides the first tag (D8 in LoHuWiKa `docs/OPEN_QUESTIONS.md`) and 1.0.0.
- Every ticket names its `Version impact`. Every entry under `[Unreleased]` in
  `CHANGELOG.md` names its impact too.
