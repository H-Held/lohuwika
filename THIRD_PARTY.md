# Third-party components

LoHuWiKa is written in Rust. The engine crates (`lohuwika-core`, `lohuwika-spice`)
have no third-party dependencies. The command line tool, the MCP server, the trace log, the
layout analysis and the library crates use the crates below; `cargo deny check` enforces the licence allowlist in
[deny.toml](deny.toml).

## Rust crates (lohuwika-cli, lohuwika-trace, lohuwika-layout, lohuwika-route, lohuwika-libformat, lohuwika-libcheck, lohuwika-mcp)

Direct dependencies:

| Crate | Version | Licence | How it is used |
|---|---|---|---|
| toml_edit | 0.22.27 | MIT OR Apache-2.0 | Parses TOML for the library validator (`lohuwika-libformat`, default features off, `parse` only); through `lohuwika-libformat` also the layout config `lohuwika-layout.toml` (`lohuwika-layout`) and `[kicad.parts]` of the project file (`lohuwika-spice`, LoHuWiKa#242). |
| serde_json | 1.0.157 | MIT OR Apache-2.0 | `lohuwika-trace` and `lohuwika-cli`: writes and reads the JSON lines of the trace log (LoHuWiKa#045). `lohuwika-layout`: reads baselines, escapes strings (LoHuWiKa#032). `lohuwika-libcheck`: dev-dependency of the tests only, reads the JSON output of the tool. |
| roxmltree | 0.20.0 | MIT OR Apache-2.0 | `lohuwika-cli`: dev-dependency of the tests only; checks that the JUnit XML of `--report junit` is well-formed (LoHuWiKa#055). No dependencies of its own. |
| ctrlc | 3.5.4 | MIT OR Apache-2.0 | `lohuwika-cli`: Ctrl+C ends `lohuwika report --watch` with exit 0 (LoHuWiKa#096) and stops `lohuwika route`, which saves its state (LoHuWiKa#107). Small, widely used; no own `unsafe` signal code in LoHuWiKa. |
| socket2 | 0.6.7 | MIT OR Apache-2.0 | `lohuwika-cli`: dev-dependency of the tests only; binds a port without listening on it (LoHuWiKa#153) |
| getrandom | 0.3.4 | MIT OR Apache-2.0 | `lohuwika-mcp`: random session and owner tokens from the system random source (LoHuWiKa#021). `std` has no portable access to it; this is the standard small crate for that. |

The PDF of `lohuwika report` (LoHuWiKa#096) is written by own code
(`crates/lohuwika-cli/src/pdf_report/`), with an own stroke font embedded as
Type 3 font: no PDF crate, no font file.

Transitive dependencies of the direct dependencies (roxmltree has none):

| Crate | Version | Licence |
|---|---|---|
| toml_datetime | 0.6.11 | MIT OR Apache-2.0 |
| winnow | 0.7.15 | MIT |
| indexmap | 2.14.2 | Apache-2.0 OR MIT |
| hashbrown | 0.17.2 | MIT OR Apache-2.0 |
| equivalent | 1.0.3 | Apache-2.0 OR MIT |
| serde_core | 1.0.230 | MIT OR Apache-2.0 |
| itoa | 1.0.19 | MIT OR Apache-2.0 |
| memchr | 2.8.3 | Unlicense OR MIT |
| zmij | 1.0.23 | MIT |
| nix | 0.32.0 | MIT (ctrlc, Unix only; `lohuwika-mcp` uses it directly with feature `user` for `getuid`: owner check of the token folder and of KiCad sockets, LoHuWiKa#021; `signal` and `process`: end the process group of `kicad-cli`, LoHuWiKa#024, LoHuWiKa#356) |
| libc | 0.2.191 | MIT OR Apache-2.0 (ctrlc through nix and dispatch2; socket2; getrandom on Unix; `lohuwika-mcp` uses it directly for the user of a KiCad socket, LoHuWiKa#351) |
| bitflags | 2.13.2 | MIT OR Apache-2.0 (nix, dispatch2) |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 (nix, getrandom) |
| cfg_aliases | 0.2.2 | MIT (build dependency of nix) |
| dispatch2 | 0.3.1 | Zlib OR Apache-2.0 OR MIT (ctrlc, macOS only) |
| block2 | 0.6.2 | MIT (dispatch2, macOS only) |
| objc2 | 0.6.5 | MIT (dispatch2, macOS only) |
| objc2-encode | 4.1.0 | MIT (objc2, macOS only) |
| windows-sys | 0.61.2 | MIT OR Apache-2.0 (ctrlc, socket2; Windows only; `lohuwika-mcp` uses it directly for the user of the KiCad pipe, LoHuWiKa#351) |
| windows-link | 0.2.1 | MIT OR Apache-2.0 (windows-sys) |
| r-efi | 5.3.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later; used under MIT (getrandom, UEFI targets only, not built for our targets) |
| wasip2 | 1.0.4+wasi-0.2.12 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT (getrandom, WASI targets only, not built for our targets) |
| wit-bindgen | 0.57.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT (wasip2, WASI targets only) |

## Ported source code (lohuwika-math)

`crates/lohuwika-math` has no dependencies. It contains source code ported from
two projects. Each module file keeps the full licence text and the original
copyright notices.

| Source | Version | Licence | Files in LoHuWiKa | Functions |
|---|---|---|---|---|
| ARM Optimized Routines | v24.01 | MIT (upstream: MIT OR Apache-2.0 WITH LLVM-exception) | `crates/lohuwika-math/src/aor/` (`mod.rs`, `exp.rs`, `log.rs`, `pow.rs`, `data.rs`) | `exp`, `ln`, `powf` |
| rust-lang/libm (from musl libc and FreeBSD msun) | 0.2.11 | MIT | `crates/lohuwika-math/src/fdlibm/` (all files) | `ln_1p`, `sin`, `cos`, `atan`, `tanh`, `sinh`, `cosh`, `cbrt` |

Changes against upstream: no FMA paths, no unsafe code, no exception flags; for
speed `sinh` and `tanh` use `exp` instead of `expm1` for larger arguments,
`sin`/`cos` select the quadrant without a branch and reduce all arguments up to
`2^20 pi/2` with the general Cody-Waite step. Details: the header of each
module.

The former C++ implementation used toml++ (MIT) and could optionally link
SuiteSparse KLU (LGPL-2.1-or-later) dynamically. Both were removed with the
C++ code in phase R4 of the [Rust migration](docs/RUST_MIGRATION.md).
