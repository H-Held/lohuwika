# Open questions and gaps

Things that are not decided, not specified or not verified yet, across all
LoHuWiKa repositories. Each item names who decides or which task closes it.
Remove an item when it is resolved and note the decision in the relevant
document. Ticket questions to Henry go to [decisions/](../decisions/README.md).

## Decided on 2026-11-29 (Henry)

| # | Decision | Still open |
|---|---|---|
| D1 | Fork name: `lohuwika-eda`. Owner H-Held, remote: GitHub fork of the KiCad mirror, [H-Held/lohuwika-eda](https://github.com/H-Held/lohuwika-eda), branches `mspice-eda/10.0-dev` and `mspice-eda/10.0` (2026-12-03) | GitLab fork only for upstream merge requests, when needed |
| D2 | Base: KiCad 10.0.8 | - |
| D3 | `lohuwika-mcp` in Rust | own repository, licence (below) |
| D5 | `egui`/`eframe` with `wgpu` | - |
| D6 | `lohuwika-emu/bridge` in Rust with a C ABI | - |

## Decisions for the maintainers

| # | Question | Proposal | Affects |
|---|---|---|---|
| D3 | Repository and licence of `lohuwika-mcp` (language decided: Rust) | own repository under the LoHuWiKa licence (protobuf with `prost`, transport with an `nng` binding, both permissively licensed) | INT-10 |
| D4 | Company prefix for library ids | `<company>_*` next to `generic_*` | library SPEC, VERSIONING |
| D7 | Default AI provider and model in the chat, cost limits per session | no default; user chooses; configurable token/cost limit with warning | KICAD_FORK.md section 9 |
| D8 | First release: when to tag v0.1.0 and what it contains | **Decided (Henry, 2026-12-09):** first tag `v0.1.0` in all four repositories (eda: `lohuwika-eda-v0.1.0`), content and order in [RELEASE_0.1.0.md](RELEASE_0.1.0.md) | VERSIONING |
| D9 | Documentation hosting (GitHub Pages or only Markdown in the repository) | Markdown first, Pages once the API exists | - |
| D10 | Status of the old internal tickets (013 superseded, tickets in review) | close or mark superseded | internal repository |

## Specifications not written yet

| Gap | Closed by |
|---|---|
| Engine API (C ABI, JSON-RPC methods, error codes) | INT-14 |
| Co-simulation protocol | SIL-00 |
| Project sidecar file format `<project>.lohuwika.toml` (devices, probes, tests) | INT-09 |
| Event format of the activity stream (complete list of kinds and fields) | INT-11 |
| MCP tool definitions (names, arguments, results, permission level) | INT-10, INT-15 |
| Mapping of library parts to KiCad `Sim.*` symbol fields | INT-01 |
| Thermal coupling between parts (LED and driver on one heat sink) | not planned yet; candidate for a new LIB/ENG task |
| Profiles shipped with the library (solar day, wind, drive cycle): source data must be under an open licence | LIB-08 |

## Not verified yet

| Item | How to verify |
|---|---|
| CI on GitHub: `49d1984` failed on Linux, passed on Windows. CLI test fixed (TC-001-1). 4 golden cases still fail | [decision](../decisions/closed/2026-12-01-001-golden-linux.md), then check the Actions tab |
| Build on macOS | run `cargo test --workspace` on a Mac, or add `macos-latest` to the CI matrix |
| Values of all 24 library parts (all `draft`) | compare against cited datasheets, then raise `quality` |
| Whether KiCad would accept an upstream event-subscription API | ask on the KiCad developer list before writing the patch |
| Licence model (Apache-2.0 + Commons Clause) | lawyer or HTW legal office before the first release |
| Joint installer: may GPL parts and Commons Clause parts ship together | legal check before the first release |
| Rights in contributions: the DCO (`git commit -s`) transfers no rights to Henry and does not allow a later licence change. `AUTHORS` already names a second person. Is a contributor licence agreement (CLA) needed? Does HTW hold rights? | legal check before giving further write access |
| Name `lohuwika-eda` free? KiCad trademark rules (search on 2026-11-29 found no current rules) | clarify both before the first publication; replace program name and logos before the first installer |
| Trademark "LoHuWiKa" | direct search in DPMAregister, EUIPO eSearch, WIPO Global Brand Database |

## Known limitations (review of the Rust port, 2026-11-30)

The port keeps the behaviour of the C++ engine, so these were not changed in
phase R4. Each needs a decision and then a task with positive and negative
tests.

| Limitation | Example | Same in C++ |
|---|---|---|
| Subcircuit expansion has a depth limit but no size limit: a small netlist can expand exponentially and run until memory or time runs out. | 39 levels of `.subckt s<i>` with two `X` instances of `s<i-1>` each (about 2 KB) | yes (checked) |
| An include cycle reports `include depth exceeded` and then follow-up errors (for example `duplicate element name after flattening`) from the partly read copies. | `main.cir` includes `i0.cir`, which includes `main.cir` | yes (checked, same text) |
| Error messages echo the whole offending expression or source line, also when it is very long. | a 200 000-level nested expression gives about 400 KB on standard error | not compared |
| Name suggestions for unknown names in part-file expressions take quadratic time in the length of the expression. | `probe` with 8000 nested calls of an unknown function: 2.6 s (debug build) | not compared |
| Dense LU is the default solver; large circuits are slow without `Settings::linear_backend = Plan`. KLU is not ported. | 3000-node resistor chain, `.tran 1u 2u`: 19 s | C++ used KLU when built with it |

## Repository settings to do on GitHub

Check what GitHub offers for these rules during setup.

- `main`: rule "Restrict updates", bypass only for Henry. Similar rule for
  version tags (`v*`).
- `main`, `dev`, `rust`: no force-push, no deletion. `dev`: **no** pull request
  requirement, because team AIs merge directly.
- Default branch `dev`, so new clones have the current tickets.
- Admin rights only for Henry. 2FA for everyone. Write access only for the team.
- Private vulnerability reporting on (SECURITY.md refers to it).
- DCO app installed.
- Invite Lucas Roy David (`Livadlol`) as collaborator.
- Create `lohuwika-emu` and `lohuwika-studio` on GitHub and push.
