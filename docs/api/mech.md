# Board mechanics (`lohuwika mech`)

Eigenfrequencies (modal analysis) of a board with part masses and supports.
Reads the saved KiCad 10 board file (`.kicad_pcb`); no KiCad needed at run
time. Ticket: LoHuWiKa#103. Static bending follows with LoHuWiKa#040 on the same
plate model.

## Command line

```text
lohuwika mech modal <board.kicad_pcb> [--modes <n>] [--config <file>]
                  [--json <file>] [--png-dir <dir>]
```

| Option | Meaning |
|---|---|
| `--modes <n>` | number of modes, 1 to 100. Default 6 |
| `--config <file>` | config file (below). Default: `lohuwika-mech.toml` next to the board, if it exists |
| `--json <file>` | also write the result as JSON (below) |
| `--png-dir <dir>` | one image per mode, `mode_01.png`, `mode_02.png`, ...; the folder is created |

Standard output: text table (mode, frequency in Hz, kind, effective mass
share, place of the largest deflection). Standard error: notices, one per
line, also in the JSON field `notices`:

- `notice: no supports; free-free modes (first 6 are rigid body)`
- `no mass for: <ref>, <ref>, ...` (parts without mass, mounting holes excluded)
- `notice: mass of <ref> (<m> g) is more than 100 times the board mass (<m> g)`
- `notice: board has no thickness; 1.6000 mm assumed`
- `notice: clamp from (<x>, <y>) to (<x>, <y>) mm touches no board edge`
- `notice: mass_g '<text>' of <ref> is not a number >= 0` (part then counts as without mass)

## Model

- **Shape.** Closed loops of `Edge.Cuts` (lines, arcs, rectangles, circles,
  polygons; on the board and in footprints). The largest loop is the outline,
  the others are cutouts. End points within 0.001 mm are joined.
- **Mesh.** Structured grid of rectangular elements over the outline box,
  cells of at most `element_mm` (default 2.5 mm); the box is split exactly. A
  cell belongs to the board when its centre is inside the outline, outside
  every cutout and outside every mounting hole drill. Curved edges are
  therefore stepped at the element size. At most 200000 cells.
- **Plate.** Shear-deformable (Mindlin-Reissner) 4-node elements, MITC4
  transverse shear (no shear locking for thin boards), shear factor 5/6,
  rotary inertia, consistent mass. A plane-stress membrane part carries the
  in-plane motion; for a flat board it does not couple with bending, so both
  are solved apart and merged by frequency. A free board therefore has 6
  rigid body modes: 3 out of plane, 3 in plane.
- **Material.** Isotropic, `[mech]` below. Default FR-4: E 22 GPa, nu 0.15,
  rho 1900 kg/m^3 (assumed typical datasheet values). Copper and solder mask
  are not modelled separately. Thickness: `[mech] thickness_mm`, else the
  board thickness (`general thickness`), else 1.6 mm with a notice.
- **Supports.** Mounting holes: footprints with `MountingHole` in the library
  id, and every `[[hole]]` of the config. All mesh nodes within the pad
  radius (screw head) are held; without such a node the nearest node.
  `pinned` (default): deflection and in-plane motion held, rotations free.
  `fixed`: everything held. `free`: only the drill is cut out. Edge clamps:
  mesh edge nodes within half an element of the segment `from`-`to`. A
  `pinned` clamp along x or y also holds the rotation along the edge ("hard"
  simple support, as in the Navier solution); a slanted pinned clamp holds
  deflection and in-plane motion only.
- **Masses.** Config `[[mass]]` wins over the footprint property `mass_g`
  (a schematic field with this name reaches the board as footprint property).
  The mass is spread evenly over the mesh nodes inside the courtyard box
  (`F.CrtYd`, `B.CrtYd`; without courtyard the pad box); with no node inside
  it goes to the nearest node. Only translational inertia of parts.
- **Solver.** `K x = omega^2 M x`, banded Cholesky of `K + (2 pi 1 Hz)^2 M`,
  subspace iteration with Rayleigh-Ritz, stop at a relative eigenvalue change
  below 1e-9.
- **Validation** (tests `crates/lohuwika-layout/tests/mech.rs`): simply
  supported 100 x 80 x 1.6 mm FR-4 plate, first 3 modes within 2 % of
  Navier; free-free plate 6 modes at most 1 Hz; halving the element size
  changes the first frequency by less than 1 %.

## Config

```toml
[mech]
e_gpa = 22          # Young's modulus, GPa
nu = 0.15           # Poisson's ratio, 0 <= nu < 0.5
rho_kg_m3 = 1900    # density
thickness_mm = 1.6  # optional, overrides the board
element_mm = 2.5    # largest element side

[[hole]]            # support of a mounting hole; also makes any footprint a hole
ref = "H1"
support = "fixed"   # fixed, pinned (default), free

[[clamp]]           # edge clamp along a segment of the outline
from = [0, 0]       # mm, board coordinates
to = [100, 0]
support = "pinned"  # fixed, pinned (default)

[[mass]]
ref = "U1"
mass_g = 20
```

Unknown keys and wrong types are errors (E1334).

## JSON

One object, sorted keys, numbers with 4 decimals (as `layout`). Schema:
[mech.schema.json](mech.schema.json).

| Field | Meaning |
|---|---|
| `tool` | `"mech modal"` |
| `board`, `board_sha256` | file name of the board and SHA-256 of its bytes |
| `config`, `config_sha256` | file name and SHA-256 of the config; `null` without config |
| `material` | `e_gpa`, `nu`, `rho_kg_m3`, `thickness_mm` used |
| `mesh` | `element_mm` (asked), `dx_mm`, `dy_mm` (used), `elements`, `nodes` |
| `supports` | per mounting hole: `ref`, `support`, `x_mm`, `y_mm`, `nodes` (held nodes) |
| `clamps` | per clamp: `from_mm`, `to_mm` (`[x, y]`), `support`, `nodes` |
| `masses` | per part with mass: `ref`, `mass_g`, `source` (`config` or `board`), `nodes` |
| `no_mass` | refs of parts without mass |
| `board_mass_g`, `total_mass_g` | board alone; board plus parts |
| `modes` | per mode, lowest first: `mode` (1, 2, ...), `frequency_hz`, `kind` (`out_of_plane` or `in_plane`), `effective_mass_share`, `max_deflection` (`x_mm`, `y_mm`), `png` (file name or `null`) |
| `notices` | the notices of standard error |

`effective_mass_share`: effective modal mass out of the board plane divided by
`total_mass_g`; 0 for in-plane modes. Over all modes of a free board the shares
add up to 1 (rigid translation carries all of it).

Images: out-of-plane modes show the signed deflection (blue, white, red),
in-plane modes the size of the motion (white to red), both normalised to the
largest value; grey outside the board. Up to 8 pixels per mm, longest side at
most 800 pixels.

## Exit codes and errors

| Exit | When |
|---|---|
| 0 | run ok (notices are not errors) |
| 1 | board, config, mesh, solver or output error |
| 2 | `--modes` out of range (E1331), invalid command line, or an output that is an input or another output |

The board, the config and the JSON are never replaced by an image, nor the board and the config by the JSON.
All images of `--modes` count. The call then writes nothing
([more on this check](transient.md#files-that-are-never-replaced)). Examples:
`--png-dir: 'q/mode_01.png' is the config file`, `--json and --png-dir write the same file 'p/mode_01.png'`.

Errors go to standard error, one line, exact text. Board read errors are the
ones of `layout` (E0700, E0701).

| Code | Text |
|---|---|
| E1330 | `error E1330: board outline is not closed at (<x>, <y>) mm`; `error E1330: board has no outline on Edge.Cuts` |
| E1331 | `error E1331: --modes must be 1..100` (exit 2) |
| E1332 | `error E1332: mounting hole '<ref>' not found` |
| E1333 | `error E1333: cannot write '<file>': <os reason>`; images are written before the JSON, so a failed image leaves no JSON |
| E1334 | `error E1334: cannot read config '<path>': <reason>`; `error E1334: invalid config <file>:<line>: <problem>` (syntax, unknown key, type, `part '<ref>' not found` in `[[mass]]`) |
| E1335 | `error E1335: mesh has <n> cells; raise element_mm (limit 200000)`; `error E1335: mesh has no elements; element_mm <h> is too large for the board` |
| E1336 | `error E1336: eigen solver did not converge after <n> iterations`; `error E1336: eigen solver failed: matrix not positive definite` |
