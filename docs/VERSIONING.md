# Versioning and compatibility

LoHuWiKa is split over several repositories. This document defines how their
versions relate, so that any combination a user installs either works or says
clearly why not.

## Repositories

| Repository | Content | Licence |
|---|---|---|
| LoHuWiKa | engine, CLI, library format and generic parts, protocol and API specifications | Apache-2.0 + Commons Clause; parts CC BY 4.0 |
| lohuwika-studio | standalone GUI (Rust) | Apache-2.0 + Commons Clause |
| lohuwika-emu | emulator endpoints (ESP32, AVR, STM32) | GPL-2.0-or-later (simavr/ GPL-3.0-or-later) |
| lohuwika-eda | optional KiCad fork (C++), base KiCad 10.0.8 | GPLv3 |
| lohuwika-mcp (does not exist yet) | connects KiCad and LoHuWiKa, API/MCP server, AI chat (Rust) | proposal: like LoHuWiKa (D3) |

## What carries a version

| Item | Scheme | Where it is declared | Breaking change means |
|---|---|---|---|
| Each repository release | SemVer `MAJOR.MINOR.PATCH` | annotated git tag `vX.Y.Z` (lohuwika-eda: `lohuwika-eda-vX.Y.Z`), `Cargo.toml` | removed or changed public behaviour |
| Library format | `format_version = "MAJOR.MINOR"` | every `library.toml` and part file | old files no longer valid |
| Co-simulation protocol | integer `protocol = N` | handshake message | old endpoints cannot talk |
| Engine API (C ABI, JSON-RPC) | `api = "MAJOR.MINOR"` | every response, `lohuwika --version --json` | removed method or changed meaning |
| A library (collection of parts) | SemVer | its `library.toml` | part removed, pin changed |

Before 1.0, a MINOR increase may break; this is stated in the changelog.

Repository releases: X = completely new or fundamentally changed, Y = new
feature, Z = bug fix or docs. Highest impact since the last tag counts,
positions to its right become 0. Henry decides the first tag (D8) and 1.0.0.
Full rule: [WORKFLOW.md](WORKFLOW.md#versions).

## Compatibility rules

- The engine reads every library format version with the same MAJOR and an
  equal or lower MINOR. Unknown newer MINOR fields give a warning, not an
  error; a newer MAJOR gives error E0003 with the supported range.
- Protocol: both sides send the versions they support in `hello`; the highest
  common one is used; no common version gives a clear error naming both
  ranges.
- API: clients send the API version they expect; the server answers with its
  own; a different MAJOR is refused with an error that names both.
- Each repository's README has a compatibility table: "lohuwika-studio 0.3
  works with LoHuWiKa 0.4 to 0.5 (api 1.x)".

## Combining libraries

Libraries from different sources (the generic library, a company library, a
project's own parts) are combined with `lohuwika-libcheck merge` or by listing
them as dependencies in a project's `library.toml`:

- Ids must be unique; a company prefix (for example `acme_*`) avoids clashes
  with `generic_*`.
- A conflict is only resolved by an explicit `[[overrides]]` entry, never
  silently.
- Each dependency names a version range; the validator checks it.
- The merged result records where each part came from.

## Releases

- Branches: `main` (stable, tags), `dev` (integration), `ticket/NNN-slug`; see
  [WORKFLOW.md](WORKFLOW.md#branches). lohuwika-eda: `mspice-eda/10.0` (like
  `main`), `mspice-eda/10.0-dev` (like `dev`).
- `rust` takes no new work. It was merged into `dev` and `main` on 2026-11-30.
- Only Henry, or his AI on his explicit order, updates `main` and sets tags.
- A release is an annotated tag on `main` with a changelog entry (`CHANGELOG.md`, Keep a
  Changelog style), built and tested by CI on Windows and Linux; binaries are
  attached to the GitHub release.
- Cross-repository changes (for example a new protocol message) are released
  in this order: specification in LoHuWiKa, LoHuWiKa implementation, then the
  other repositories, each declaring the new minimum version.
