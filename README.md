# LoHuWiKa

LoHuWiKa is a circuit simulator for transient analysis of board-level
electronics. It runs from the command line on Windows and Linux and comes
with an open part library format that people and language models can extend.

**New here?** [Getting started](docs/GETTING_STARTED.md): install, first
simulation, own checks and CI in 15 minutes.

> Status: early. The engine was taken over from an internal research project
> in C++ and has been rewritten in Rust ([migration](docs/RUST_MIGRATION.md)).
> Interfaces and file formats will change before version 1.0.

## What is in this repository

| Folder | Content |
|---|---|
| [crates/](crates/) | Rust workspace: simulator core, SPICE front end, the `lohuwika` command line tool and the library validator `lohuwika-libcheck` |
| [library/](library/) | Part library format, generic parts, load models, guides |
| [engine-golden/](engine-golden/) | Reference outputs of the former C++ engine and the benchmark comparison |
| [site/](site/) | Website with downloads ([h-held.github.io/lohuwika](https://h-held.github.io/lohuwika/), from release 0.1.0); images: `scripts/site_images.py` |
| [docs/](docs/) | Design notes, [architecture](docs/ARCHITECTURE.md), [roadmap](docs/ROADMAP.md), [tasks](docs/TASKS.md), [open questions](docs/OPEN_QUESTIONS.md), [versioning](docs/VERSIONING.md), [product plan](docs/PRODUCT_PLAN.md), [workflow](docs/WORKFLOW.md), [testing](docs/TESTING.md) |
| [tickets/](tickets/) | Ticket board and tickets. Valid only on `dev` |
| [decisions/](decisions/) | Open and closed decisions. Valid only on `dev` |

Related repositories: [lohuwika-studio](https://github.com/H-Held/lohuwika-studio) (GUI, planned),
[lohuwika-emu](https://github.com/H-Held/lohuwika-emu) (firmware in the loop, planned).

## Building

Requirements: a stable Rust toolchain (1.80 or newer, from [rustup](https://rustup.rs/))
on Windows or Linux (macOS should work but is not tested in CI), and a linker:

- Linux: a C compiler (`cc`, e.g. `build-essential`).
- Windows x86_64: toolchain `stable-x86_64-pc-windows-msvc`
  (`rustup default stable-msvc`) plus Visual Studio Build Tools with the
  workload "Desktop development with C++" (MSVC linker `link.exe`).
  `stable-x86_64-pc-windows-gnu` is not supported (needs `dlltool` from
  MinGW-w64, not built in CI). Windows on ARM64 is not tested.

A check command for both systems is in
[Getting started, from source](docs/GETTING_STARTED.md#from-source).

```sh
cargo build --release
cargo test --workspace
target/release/lohuwika run circuit.cir -o circuit.csv
target/release/lohuwika-libcheck check library/
```

Details, the command line usage and the supported netlist subset are in
[crates/README.md](crates/README.md).

The short alias `lhw` runs the same tool. Früher MSpice; alte Befehle/Variablen/Dateinamen funktionieren weiter. <!-- alter-name-fallback -->

## Circuit tests in CI

Put `.meas` and `.check` lines into the netlist; `lohuwika run` exits with 3
when a check fails and writes JUnit XML and JSON reports. In GitHub Actions:

```yaml
- uses: H-Held/lohuwika@v0.1.0
  with:
    netlists: circuits/**/*.cir
```

Docker image, GitLab CI and exit codes: [docs/ci.md](docs/ci.md).

Which single part failure breaks a check? `lohuwika robust circuit.cir` opens,
shorts and drifts one part at a time: [docs/api/robust.md](docs/api/robust.md).

## Compatibility

Other programs (Studio, emulators, KiCad connection, installer) compare these
numbers. `lohuwika --version --json` prints them; rules in
[docs/VERSIONING.md](docs/VERSIONING.md), API field in
[docs/api/VERSION.md](docs/api/VERSION.md).

| LoHuWiKa | api | protocol | library format |
|---|---|---|---|
| 0.1.0 | 0.1 | 0 (no co-simulation yet) | 0.2 |

The MCP server `lohuwika-mcp` ([docs/api/mcp.md](docs/api/mcp.md)) checks these at
start and in its tool `get_status`:

| lohuwika-mcp | needs LoHuWiKa api | KiCad | lohuwika-eda |
|---|---|---|---|
| 0.1.0 | 0.1 | 10.x (KiCad version from IPC `GetVersion`) | reported if present (eda#005); no range check yet |

## Contributing

Bug reports, ideas and pull requests are welcome. Please read
[CONTRIBUTING.md](CONTRIBUTING.md) first; every commit needs a
`Signed-off-by` line (`git commit -s`).

New parts are especially welcome. The library guide explains how to describe a
part from its datasheet and how to check it before you open a pull request.

## Licence

The code is licensed under the Apache License 2.0 with the Commons Clause
condition: you may use, modify and redistribute it, also inside a company, but
you may not sell LoHuWiKa itself or a service whose value comes substantially
from it. See [LICENSE](LICENSE).

Part models in `library/parts` are licensed under CC BY 4.0 unless the file
states otherwise.

The software is provided "as is", without warranty of any kind. The authors
accept no liability for damage resulting from its use, including damage to
hardware built from simulation results.

LoHuWiKa is not affiliated with Cadence (PSpice), Synopsys (HSPICE) or Analog
Devices (LTspice). Product names are trademarks of their respective owners
and are used only to describe compatibility.
