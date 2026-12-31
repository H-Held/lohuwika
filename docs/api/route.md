# Autorouter (`lohuwika route`)

Routes the nets of a saved KiCad 10 board (`.kicad_pcb`) and writes a new board
with tracks and vias. PathFinder (negotiated congestion) on a grid, all cores.
Ticket LoHuWiKa#107; based on Henry's prototype. No KiCad needed at run time, no
KiCad code linked. [Pairs, equal lengths, order of the nets](#pairs-equal-lengths-order):
LoHuWiKa#108. Post steps (stitching, zone vias, shield, via pullback):
LoHuWiKa#240, [below](#post-steps).

## Command line

```text
lohuwika route <board.kicad_pcb> [--out <file>] [--threads <n>] [--grid <mm>]
             [--nets <a,b,...>] [--max-passes <n>] [--json <file>]
             [--progress text|json] [--resume] [--config <file>]
lohuwika route <board.kicad_pcb> [--via-pullback] [--zone-vias]
             [--shield <victim>,<aggressor>] [--stitch <net>]
             [--out <file>] [--json <file>] [--config <file>]
```

| Option | Meaning |
|---|---|
| `--out <file>` | output board. Default `<board>-routed.kicad_pcb` next to the input. Never the input itself (E1363) |
| `--threads <n>` | worker threads. Default: all cores. The result is the same for every `n` |
| `--grid <mm>` | cell size, `> 0` and `≤ 1` mm (E1361). Default 0.1 |
| `--nets <list>` | route only these nets (comma separated). Other nets stay obstacles |
| `--max-passes <n>` | negotiation passes. Default 60 |
| `--json <file>` | write the result (below) |
| `--progress text\|json` | progress lines on standard error. Default `text` |
| `--resume` | continue from `<out>.route-state` |
| `--config <file>` | [config](#config-file-lohuwika-layouttoml). Default `lohuwika-layout.toml` next to the board |
| `--via-pullback` | post step: move vias off pads |
| `--zone-vias` | post step: one via per SMD pad of a net with a zone |
| `--shield <victim>,<aggressor>` | post step: shield vias between the tracks of two nets |
| `--stitch <net>` | post step: via stitching of the zones of `<net>` |

The original board is never changed. Existing tracks, vias and copper stay as
they are; the router only adds `segment` and `via` items before the last `)`
of the file. If `<board>.kicad_pro` or `<board>.kicad_dru` exist and the
output has none, they are copied next to the output, so KiCad checks the result
with the same rules.

## Exit codes and errors

| Exit | When |
|---|---|
| 0 | all nets routed; post steps: done, also with nothing to do |
| 1 | input error: board, rules, config, state (E1360, E1362, E1366 to E1369) |
| 2 | invalid command line (E1361, E1363, E1364, E1365, usage) |
| 3 | at least one net unrouted, `match_failed` or `pair_uncoupled` ([findings](#pairs-equal-lengths-order)); everything routed is written. Post steps: a via that cannot move or a pad without room for its zone via; the rest is written |
| 130 | stopped with Ctrl+C; state saved, no board written |

Errors go to standard error, one line, exact text:

| Code | Text |
|---|---|
| E1360 | `error E1360: cannot read board '<file>': <reason>`; reason also `not a KiCad 10 board (version <n>)`, `line <n>: <problem>` or `via at (<x>, <y>): layers '<a>', '<b>' are not copper layers` (blind or buried via) or `<n> copper layers; at most 63 are supported` (KiCad allows 32) |
| E1361 | `error E1361: --grid must be > 0 and ≤ 1 mm` |
| E1362 | `error E1362: route state belongs to another board (hash mismatch)` |
| E1363 | `error E1363: --out must differ from the input board`; input unchanged |
| E1364 | `error E1364: unknown net '<net>'` (`--nets`, `--stitch`, `--shield`, `shield_net`) |
| E1365 | `error E1365: net '<net>' has no zone` (`--stitch <net>`; `--shield` when the shield net has no zone); no file written |
| E1366 | `error E1366: cannot write '<file>': <reason>` (output, state, JSON) |
| E1367 | `error E1367: invalid config <file>:<line>: <problem>`, `error E1367: invalid config <file>: unknown copper layer '<layer>'`, `error E1367: invalid config <file>: unknown net '<net>'`, `error E1367: cannot read config '<file>': <reason>`, `error E1367: invalid rules <file>: <problem>` (`.kicad_pro`, `.kicad_dru`) |
| E1368 | `error E1368: cannot use route state '<file>': <reason>`; reasons: `made with other options (grid, nets, layers or rules differ)` (also order and pairs), `not a route state file`, `file is cut off`, `file is damaged`, a read error |
| E1369 | `error E1369: grid has <n> cells; raise --grid` (over 200 million cells on all routing layers; `<n>` is `more than 340282366920938463463374607431768211455` when the count does not fit 128 bits), `error E1369: board has <n> nets; at most 65533 are supported` |

Unrouted nets, on standard error before the exit with code 3:

```text
route: <n> nets unrouted: <net>, <net>, ...
```

Reasons (JSON `nets_unrouted[].reason`): `no path to <pad>, ...` (a pad or
group cannot be reached, for example inside a keepout), `conflict left after
the last pass` (net removed so that the rest is clean), `clearance check
failed` (own final check, should not happen).

## Progress and resume

After every pass, on standard error:

```text
route: pass <k>: <n> conflicts, <m> nets open
```

`<n>`: nets whose copper comes too close to another net. `<m>`: nets with a
conflict or an unreachable pad. With `--progress json` the same as one JSON
line: `{"conflict_cells":<c>,"conflicts":<n>,"open":<m>,"pass":<k>}`.

After every pass the state goes to `<out>.route-state`. Ctrl+C stops after the
current batch of nets (exit 130,
`route: interrupted after pass <k>; state saved to '<file>', continue with --resume`).
`--resume` continues with pass `k + 1` and gives the same result as a run
without stop. The state names the board by its SHA-256 (E1362) and the
options grid, nets, layers and rules (E1368).

State format: line `LOHUWIKA-ROUTE-STATE 1`, one JSON line (board hash, options
hash, pass, present factor as `f32` bits, nets to route, current and best
routes as grid states), then the history as little-endian `f32` per routing
layer and cell.

## Pairs, equal lengths, order

LoHuWiKa#108. All three are set in the [config](#config-file-lohuwika-layouttoml); pairs are also found by name.

**Differential pairs.** Nets `<name>_P` and `<name>_N`, or `<name>+` and `<name>-`, and those of
`route.pairs.nets`. Both nets get one coupled section before all other nets: side by side on one layer, with
`diff_pair_width` and `diff_pair_gap` of their net class (KiCad default 0.2 and 0.25 mm; `diff_pair_gap` also
from `.kicad_dru`). Between the two nets this gap counts, also when it is smaller than the clearance of the class; as
in KiCad, not when it is smaller than a clearance of `.kicad_dru`, and not for nets whose names do not make a pair.
The section
joins the two pads of each net that lie farthest apart, with 45° corners; the ends run straight to the pads. Pads
on another layer and further pads are joined by the router. No coupled section, so both nets are routed alone: a
net with less than two pads, with tracks already, with a zone, not in `--nets`, no room, or a search of more than 6
million states (a large free board with a fine grid). Then the track width of the class counts. Two nets with the
names of a pair, but a class whose track is more than twice as wide as its pair width (`BAT+`, `BAT-`), are no pair;
a warning says so. `route.pairs.nets` makes them one.

**Equal lengths.** After routing, every net of a `[[route.match]]` group that is shorter than the longest one by
more than `tolerance_mm` gets bumps with cut corners in its straight tracks, at most 10 mm high. Coupled sections
and tracks of the input stay as they are. Length: all tracks of a net, also those of the input, without vias. Nets
that are not in `--nets` count with their tracks, but do not change.

**Order.** Nets of `route.order` are routed first, one after the other, and keep their route; the other nets go
around them. Only a conflict with themselves or with each other routes them again. The coupled sections of pairs come
before; those of pairs with a net in the order first. When a conflict stays after the last pass, they are the last to be removed. Tracks and vias of the
input are never moved, locked or not.

Lines on standard error:

```text
route: order: <net>, <net>, ...
route: pair_incomplete: <net>
route: pair_uncoupled: <net>, <net>: <length> mm
route: match_failed: <name>: <shortfall> mm
```

| Finding | Meaning | Exit |
|---|---|---|
| `pair_incomplete` | `<name>_P`, `<name>+` or `<name>-` without a partner net; the net is routed alone. Not for `<name>_N`: most are active low | 0 |
| `pair_uncoupled` | one net of the pair has more than `max_uncoupled_mm` of track outside of the coupled section | 3 with `[route.pairs]` in the config, else 0 |
| `match_failed` | no room for the length; the largest length that is missing | 3 |

When nets stay unrouted on a board with pairs, a line names the way to route without them.

Not matched: the lengths of vias, and the two nets of a pair inside of their coupled section.

## Post steps

LoHuWiKa#240. Each option is one step on an existing board, alone or
together. With any of them the board is not routed: the steps work on the
input and write `--out` (default `<board>-routed.kicad_pcb`); `--grid`,
`--nets`, `--threads`, `--max-passes`, `--progress` and `--resume` have no
effect. Order: pullback, zone vias, shield, stitching. Existing copper stays,
only moved vias change their `at`.

Every new or moved via and every new track keeps all rules of
[What is read](#what-is-read) (own exact check of [Checks](#checks)) against
the whole board and the copper added before it, lies inside the board outline
and keeps the net clearance (zone vias: the rework clearance) from every pad
edge. Via size and drill, track width: net class of the net (moved vias keep
their size). Zones: all copper zones of a net, outline only; refill zones
after the step (KiCad: `B`).

| Step | What it does |
|---|---|
| `--via-pullback` | Every via that touches a pad moves to the nearest free place (16 directions, steps of 0.05 mm, at most 3 mm). A track of its net joins the old centre and the new place on every layer where the via had a pad of its net or a track end. A via inside a zone of its net stays inside it |
| `--zone-vias` | Every SMD pad (one copper layer) of a net with a zone gets one via inside a zone of its net, pad edge to via edge `zone_via_clearance_mm` (0.6 mm) or up to 1 mm more, joined to the pad centre by a track on the pad layer. Via edge to every other pad edge at least the same. Not for THT pads, not for nets without a zone. A pad with a via of its net within 2 × the clearance in the input is skipped, also a pad that one track joins to a via of its net up to 1 mm beyond the clearance, so a second run adds nothing |
| `--shield <v>,<a>` | Vias of `shield_net` (`GND`) on the middle line between every pair of tracks of `<v>` and `<a>` on one layer that run side by side: at most 5° apart, centre lines at most 5 mm apart. Vias `shield_pitch_mm` (1.5 mm) apart, centred on the stretch both tracks cover, never outside it; only inside a zone of the shield net. Tracks unchanged |
| `--stitch <net>` | Vias of `<net>` on the points (i · p, j · p) of the board coordinates, p = `stitch_pitch_mm` (2.5 mm), that lie inside zones of the net on two copper layers (one, if all its zones are on one layer) |

Standard error, one line per step that did something, then the end:

```text
route: via-pullback: <n> vias moved
route: via-pullback: no free place for <n> vias: (<x>, <y>), ...
route: zone-vias: <n> vias added
route: zone-vias: no room at <n> pads: <REF.PAD>, ... (board file order)
route: shield <v>,<a>: <n> vias added
route: stitch <net>: <n> vias added
route: nothing to do
```

`route: nothing to do`: no step changed the board (exit 0, output = input).
The two `no ...` lines give exit 3. JSON (`--json`): `board`, `out`,
`board_sha256`, `post` (per step `{"vias": <n>, "failed": [...]}`; keys
`via_pullback`, `zone_vias`, `shield`, `stitch`), `tracks`, `vias` (added),
`vias_moved`, `project_files_copied`, `warnings`.

## Config file `lohuwika-layout.toml`

```toml
[route]
order = ["CLK", "VCC"]          # first net first

[route.pairs]
by_name = true                  # default
nets = [["CAN_H", "CAN_L"]]     # positive, negative; for other names
max_uncoupled_mm = 2.0          # default, 0 to 100

[[route.match]]
name = "bus"                    # default: the net names, joined by commas
nets = ["D0", "D1", "D2"]       # two or more, in one group only
tolerance_mm = 0.5              # above 0, at most 100
```

[Pairs, equal lengths, order](#pairs-equal-lengths-order). A net that is not on the board is E1367.

```toml
[route.layers]
"In1.Cu" = "blocked"
"In2.Cu" = "blocked"
```

```toml
[route.post]
stitch_pitch_mm = 2.5
zone_via_clearance_mm = 0.6
shield_pitch_mm = 1.5
shield_net = "GND"
```

Post steps, defaults shown. Numbers `> 0` and `≤ 100` mm, else E1367
`route.post.<key> must be a number > 0 and ≤ 100 mm`; unknown keys E1367
`unknown key 'route.post.<key>'`.

Per copper layer `route` (default) or `blocked`. A blocked layer carries no
tracks; vias pass through it. Copper zones of a net on a blocked layer
(planes) are reached with a via. Other sections of the file belong to
`lohuwika layout` and are skipped.

## What is read

- Copper layers of the `(layers ...)` table (`signal`, `power`, `mixed`,
  `jumper`).
- Pads with net, shape (`rect`, `roundrect`, `oval`, `circle`, `trapezoid`,
  `custom` as its box), local clearance, drill. Mechanical holes.
- Existing tracks, arcs and vias: fixed. They are obstacles for other nets and
  connections of their own net.
- Copper graphics on copper layers (`gr_*`, `fp_*`): obstacles.
- Rule areas (keepouts) with `tracks not_allowed` or `vias not_allowed`.
- Copper zones: on blocked layers via targets of their net. Zones on routing
  layers are ignored: refill zones after routing (KiCad: `B`).
- Board outline from `Edge.Cuts`; cells outside are blocked.
- Rules: net classes (clearance, track width, via size and drill, pair width and gap) from
  `<board>.kicad_pro` (`net_settings.classes`, `netclass_patterns` with `*`
  and `?`, `netclass_assignments`), board minimums (edge clearance, hole
  clearance, hole to hole, track width, clearance). Without project file the
  KiCad 10 defaults (clearance 0.2, track 0.2, via 0.6 / 0.3, edge 0.5, hole
  clearance 0.25, hole to hole 0.25 mm).
- `<board>.kicad_dru` constraints `clearance`, `track_width`, `via_diameter`,
  `hole_size`, `diff_pair_gap`, `edge_clearance`, `hole_clearance`, `hole_to_hole` (`min`,
  `opt`; units mm, mil, in, um). Conditions `A.NetClass == 'x'`,
  `A.NetName == 'x'`, `A.hasNetclass('x')` (also `B.`), joined with `||`. A
  rule with another condition applies to all nets (stricter is safe) and gives
  `route: warning: rule '<name>': condition not understood, applied to all nets`.

## Method

- Grid with cell size `--grid` over the board outline; track centre lines run
  through cell centres in 8 directions; vias are through vias.
- A cell is free for a net when its centre keeps `half width + clearance +
  margin` from copper of other nets; margin `g² / (4 h) + 0.002` mm for the
  required distance `h`, so the straight pieces between two cell centres keep
  the clearance too.
- Each net is a tree: A* from the routed part to the nearest open pad group.
  A new via keeps the hole to hole distance to the vias that the net already has.
- Cost of a cell `(1 + history) · (1 + present · occupancy)`. Present factor
  0.5, times 1.3 per pass, at most 30. Conflict cells get history 0.6 per pass
  plus 3.2 spread over 3 cells around. Every 4th pass routes all nets again,
  other passes only the conflicting ones.
- Batches of 16 nets run in parallel against the same occupancy and are
  committed in order; a net that collides with an earlier net of its batch is
  routed again. Fixed batches make the result independent of `--threads`.
- Occupancy is shared: one count per cell and item size (`u16`), no masks per
  net.
- After the last pass: the best pass, nets with conflicts removed (most
  conflict cells first), then 45° smoothing of each piece between fixed points
  (branch points, vias, pad ends), then an exact geometric clearance check.

## JSON (`--json`)

| Field | Meaning |
|---|---|
| `board`, `out`, `board_sha256` | input, output, hash of the input |
| `grid_mm`, `threads`, `passes`, `converged` | run values; `converged`: no conflict left |
| `nets_routed`, `nets_unrouted` | count; list of `{net, reason}` |
| `tracks`, `vias`, `track_length_mm` | added copper |
| `grid_bytes` | memory of the grid maps (owners, occupancy, history, search buffers) |
| `peak_rss_bytes` | peak resident memory of the process (Linux), else `null` |
| `project_files_copied` | `.kicad_pro` / `.kicad_dru` copied next to the output |
| `warnings` | rule and board warnings |
| `findings` | the findings as on standard error, without `route: ` |
| `pairs` | per pair `{nets, coupled_mm, uncoupled_mm}`: shorter coupled track, longer rest |
| `matches` | per group `{name, tolerance_mm, target_mm, nets: [{net, length_mm}]}`; `target_mm`: longest net; without unrouted nets |

## Checks

`check::check_board` checks a whole board without KiCad: clearances to copper
of other nets, keepouts, board edge, holes; connectivity per net. The tests
run it on every result; `crates/lohuwika-route/tests/kicad_drc.rs` also runs
`kicad-cli pcb drc` (ignored without KiCad).
