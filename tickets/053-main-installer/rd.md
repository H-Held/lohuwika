# 053 - Main installer: LoHuWiKa and Studio, emu and eda optional

- Status: blocked
- Difficulty: hard (two platforms, four repositories, licence duties, version checks)
- Task: none
- Requested by: Henry
- Locked by: none
- Base: dev
- Branch: ticket/053-main-installer
- Merge into: dev
- Needs: emu#018 (prebuilt emulator package), 020 (version and API version), eda#006 (eda installer in `lohuwika-eda/installer/`), legal question "Joint installer" in `docs/OPEN_QUESTIONS.md` settled before the first release
- Related: PRODUCT_PLAN "Installer", `docs/VERSIONING.md`, emu#019 (RTL on Windows), eda#001 (Windows build of the KiCad fork), eda#006, studio#007
- Decision: emu [2026-12-09-008](https://github.com/H-Held/lohuwika-emu/blob/dev/decisions/closed/2026-12-09-008-rtl-licence-ci-finish.md) point 1 (licence and link matrix)
- Version impact: Y

## Goal

The project is public. A user installs LoHuWiKa with one installer and builds
nothing. The installer always installs LoHuWiKa and Studio and offers emu and
eda as optional parts by checkbox (PRODUCT_PLAN "Installer", Henry
2026-12-09).

## Requirements

- R1: One installer per platform: Windows x64 (`lohuwika-setup-<version>-windows-x64.exe`)
  and Linux x64 (`lohuwika-<version>-linux-x64.tar.gz` with `install.sh`).
  Always installs the `lohuwika` CLI and Studio. Optional by checkbox (Windows)
  or option (`install.sh --with emu,eda`): emu (package of emu#018) and eda
  (installer of `lohuwika-eda/installer/`, Windows only until eda says
  otherwise). Unchecked parts are not copied.
- R2: Every part has a fixed version and SHA-256 in one manifest
  `parts.json` inside the installer. Before copying, the installer checks
  every file; a mismatch stops the install, names the file and leaves
  nothing installed.
- R3: Licence duties follow the emu licence and link matrix (decision
  2026-12-09-008 point 1), copied below. Every shipped part has its licence
  text in `licenses/<part>/`; GPL parts come with the complete source as a
  separate archive next to the installer and a written offer in
  `licenses/SOURCE.md`. `lohuwika-rtl` is never shipped and never in the
  source archive.
- R4: LoHuWiKa, Studio and the CLI are Apache-2.0 with Commons Clause; the
  emu parts are GPL. No installer is published (release, website, GitHub
  release asset) while the "Joint installer" row in `docs/OPEN_QUESTIONS.md`
  is open. The release job fails with
  `release blocked: OPEN_QUESTIONS "Joint installer" is not settled` while
  that row exists.
- R5: After installing, the installer runs `lohuwika --version --json` (020)
  and, if emu was chosen, `lohuwika-emu --version --json`, and checks them
  against `docs/VERSIONING.md`. An incompatible pair is named in plain words
  (which part, which version, which is needed); the install is rolled back.
- R6: Uninstall removes every installed file of every chosen part. Projects,
  libraries and settings of the user stay.
- R7: No network access during install. Everything is in the installer or
  next to it (exception after install: the ESP32-S3 ROM of emu#018 R10).
- R8: Unattended mode for tests and companies: Windows `/S /COMPONENTS=emu`,
  Linux `install.sh --yes --with emu`; same result as the dialog.
- R9: Per-user install without admin rights is possible (Windows:
  `%LOCALAPPDATA%\Programs\LoHuWiKa`, Linux: `~/.local/share/lohuwika` with links
  in `~/.local/bin`).

## Licence and link matrix (emu decision 2026-12-09-008 point 1)

| Artefact | Licence (as recorded) | How it is combined | Duty if the project passes it on |
|---|---|---|---|
| Verilator program (`bin/verilator`) | LGPL-3.0-only OR Artistic-2.0 | separate tool | licence text; source or a way to get it; changes published |
| Verilator runtime `include/verilated*.cpp` | same, used as Artistic-2.0 | compiled into `lohuwika-rtl` on the user's machine | as above, when the sources are shipped |
| `fpga/driver.cpp` | GPL-2.0-or-later | compiled into `lohuwika-rtl` | GPL text and source |
| `lohuwika-rtl` | combination of the two rows above plus the user's model | built per design, never passed on | none while never passed on |
| QEMU (Espressif fork) plus `qemu/` patches | GPL-2.0, some files GPL-2.0-only | separate child process | GPL-2.0 text and the complete source including the patches |
| `lohuwika-emu-simavr` | simavr `sim/*.c` GPL-3.0-or-later, `fifo_declare.h` LGPL-2.1-or-later; `simavr/bridge.c` GPL-2.0-or-later | statically linked into one program | only under GPL-3.0 terms: GPL-3.0 text and the complete source |
| lohuwika-emu itself | GPL-2.0-or-later | own program; LoHuWiKa talks to it over a socket | GPL text and source |

The installer adds rows for its own parts (LoHuWiKa, Studio, eda) and for every
library they link (from their `THIRD_PARTY.md`).

## Edge cases and errors

- emu not chosen: Studio shows "emu is not installed" where it needs emu;
  LoHuWiKa runs.
- Older version installed: the installer updates it in place; user data
  stays (R6).
- Not enough disk space: the installer says how much is needed before it
  copies anything.
- `rtl_verilator` on Linux needs a C++ compiler on the user's machine
  (emu#018): the installer says so when emu is chosen; it does not install a
  compiler. Windows: `planned` until emu#019 is done.
- eda chosen on Linux: not offered until eda has a Linux package.

## Affected areas

- `installer/` (new): manifest, Windows script, `install.sh`, release job
  YAML (CI is Henry's file: deliver the YAML).
- `THIRD_PARTY.md`, `docs/`, `CHANGELOG.md`.

## Out of scope

- Building the parts themselves (each repository builds its own package).
- macOS (later ticket).
- Code signing and auto-update.
- The legal answer itself (R4 only blocks the release).

## Decisions and assumptions

- 2026-12-09: Henry: one main installer for LoHuWiKa and Studio, emu and eda
  optional by checkbox; it uses the emu package of emu#018 and has the emu
  licence matrix as a requirement.
- 2026-12-09: Henry: Windows installer tool Inno Setup (own free licence, no
  runtime in the installed result).
- 2026-12-09: Henry: the installer lives in this repository under
  `installer/` (PRODUCT_PLAN: main installer outside lohuwika-eda).
- 2026-12-09: Henry: emu#018 does not ship the ESP32-S3 ROM until its terms
  are settled; emu downloads it on first start (emu#018 R10). The installer
  works offline (R7); offline, `esp32s3` needs `ESP32S3_ROM_PATH`.
- 2026-12-21: R1 takes the eda installer from eda#006, so eda#006 is in `Needs`. Added missing positive and negative checks.
