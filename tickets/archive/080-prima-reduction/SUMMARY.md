# 080 - Summary

## Result

`lohuwika layout peec <board> --reduce <q> --ports <plus>:<minus>,... [--fmax <Hz>] -o <model.cir>`: passive reduced
model of the `hf` PEEC network as a SPICE subcircuit that `lohuwika run` reads. Code: `crates/lohuwika-layout/src/peec/prima.rs`
(one line in `peec/mod.rs`), `crates/lohuwika-math/src/krylov.rs` (`Basis`, `symmetric_eigen`). Errors E1140 to E1145.
Docs: `docs/api/layout.md`, section "Tool `peec`". Version impact: Y.

Fixture `prima_two_port` (1 mm grid, 126 segments, 83 nodes, 2 ports), error by order: q=2 4.98 dB, q=3 0.12 dB,
q=4 0.019 dB, q=10 1.2e-5 dB, q=20 to 45 about 1e-12 dB. All passive (min Re Z eigenvalue 1.03e-3 ohm). 0.1 to 0.3 s.

## Decisions

- 2026-12-26: No capacitance. `hf` (049) builds R and partial L only; a C model (potential coefficients, dielectric) is
  its own work, and 047 works in `peec/` too. The node basis would take range(Cn) later; the reduction needs no change.
- 2026-12-26: Ports are `<plus>:<minus>` pairs of pads `REF.PAD` or `[[dc_source]]`/`[[dc_sink]]` names, not nets
  (ticket: "pads/nets"). RL copper has no ground, so every port needs its own minus.
- 2026-12-26: Multipoint PRIMA with split congruence `diag(W, VI)` (as SPRIM), not plain PRIMA. Plain PRIMA mixed
  node and current parts; the split keeps structure and inductive high-frequency behaviour. W = port and part nodes.
  Shifts 0 and 2π·fmax·10⁻ᵏ, k = 0..6.
- 2026-12-26: Current vectors are projected onto the Kirchhoff-consistent space before and after Gram-Schmidt.
  Without it, cancellation broke KCL and the error grew with the order (q=20 3.1 dB, q=125 5.9 dB).
- 2026-12-26: `--reduce` = number of current states; network size (E1140) = number of segments. Model has
  `node_voltages + order` states.
- 2026-12-26: Error metric `20·log10(1 + |Zr_ij − Z_ij| / sqrt(|Z_ii||Z_jj|))`, max over 0 Hz and 5 points/decade from
  fmax·1e-6 to fmax. Passivity grid 0 Hz and 50 points/decade to 10·fmax; tolerance −1e-9·max|Z|.
- 2026-12-26: New codes not named in the ticket: E1143 (port form or copper connection), E1144 (not passive, no file),
  E1145 (cannot write). Range E1140 to E1149 was assumed in the ticket.
- 2026-12-26: Subcircuit of C and linear G (VCCS) only: `lohuwika run` has no F/H/K. Port current on an internal node.
- 2026-12-26: C5 with a smooth cosine current ramp (2 ns), not an ideal step: a step into an inductive network gives
  voltage impulses. Reference: exact mesh-modal solution of the full network (spanning tree, loop currents), independent
  of the nodal reduction. Run with `method=gear`: the trapezoid rings at ±10 mV with a current source into an
  inductive port; the limit uses the BDF2 error constant 2/9 instead of 1/12.
- 2026-12-26: C6 uses the C5 limit of the 20-state model (from its reported error).
- 2026-12-26: Limits of the ticket in `crates/lohuwika-layout/tests/data/prima_limits.txt`, not in the protected oracle
  folder (as 049).

## Rejected approaches

- Krylov φ-parts as voltage basis: rank-deficient saddle block, singular reduced system.
- Filter of "held" φ directions: noise singular values up to 1e-5 relative.

## Tests

- `crates/lohuwika-layout/tests/prima.rs` (13 tests: C1, C1 vs `hf`, C2, C3, C4, C6, C7, E1142, E1143, E1145, usage,
  convergence, same output), `crates/lohuwika-cli/tests/prima.rs` (C5, C6 transient), `layout_cli::peec_through_the_cli`,
  `doc::doc_covers_the_peec_tool_and_its_codes`, unit tests of `krylov`.
- At b716de15 (dev merged): `cargo fmt --all -- --check` ok; `cargo clippy --release --workspace --all-targets --locked
  -- -D warnings` ok; `cargo deny check`: advisories ok, bans ok, licenses ok, sources ok; `cargo test --workspace
  --release --locked --no-fail-fast -j 4`: 3806 passed, 4 failed, 21 ignored. The 4 failures are the known `field`
  browser tests (no headless Chromium, accepted by Dennis): `field: test result: FAILED. 17 passed; 4 failed`.
  `layout/prima: test result: ok. 13 passed`, `cli/prima: test result: ok. 2 passed`.

## Test changes

- TC-080-1 (`unknown_tool_is_an_error`), TC-080-2 (`kelvin_through_the_cli`): the expected tool list gets `peec`.

## Open points

- Capacitance of the PEEC network (new ticket when needed; `hf` has none).
- Ports on nets (needs a ground or C model).

Last complete PROGRESS.md: commit 4980e271.
