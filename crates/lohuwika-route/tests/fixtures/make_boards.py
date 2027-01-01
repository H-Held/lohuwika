# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""Build the KiCad 10 reference boards of lohuwika-route (LoHuWiKa#107) with KiCad's own Python API.

Run from this folder: python3 make_boards.py [name ...]
Needs KiCad 10 (module pcbnew) with its standard footprint libraries. No user data: parts from
the KiCad standard libraries, nets and positions invented. The boards carry no tracks; the
router adds them.
"""

import json
import os
import random
import sys

import pcbnew

FP = os.environ.get("KICAD10_FOOTPRINT_DIR", "/usr/share/kicad/footprints")
MM = pcbnew.VECTOR2I_MM


def footprint(board, lib, name, ref, x, y, rot=0.0):
    fp = pcbnew.FootprintLoad(os.path.join(FP, lib + ".pretty"), name)
    if fp is None:
        sys.exit(f"footprint {lib}:{name} not found in {FP}")
    fp.SetReference(ref)
    fp.SetPosition(MM(x, y))
    board.Add(fp)
    fp.SetOrientationDegrees(rot)
    return fp


def soic(board, pins, ref, x, y, rot=0.0):
    names = {8: "SOIC-8_3.9x4.9mm_P1.27mm", 14: "SOIC-14_3.9x8.7mm_P1.27mm",
             16: "SOIC-16_3.9x9.9mm_P1.27mm"}
    return footprint(board, "Package_SO", names[pins], ref, x, y, rot)


def r0805(board, ref, x, y, rot=0.0):
    return footprint(board, "Resistor_SMD", "R_0805_2012Metric", ref, x, y, rot)


def header(board, n, ref, x, y, rot=0.0):
    return footprint(board, "Connector_PinHeader_2.54mm",
                     f"PinHeader_1x{n:02d}_P2.54mm_Vertical", ref, x, y, rot)


class Nets:
    def __init__(self, board):
        self.board = board
        self.items = {}

    def __call__(self, name):
        if name not in self.items:
            n = pcbnew.NETINFO_ITEM(self.board, name)
            self.board.Add(n)
            self.items[name] = n
        return self.items[name]


def pad(fp, number):
    return [p for p in fp.Pads() if p.GetNumber() == str(number)][0]


def connect(nets, name, *pins):
    for fp, number in pins:
        pad(fp, number).SetNet(nets(name))


def outline(board, x0, y0, x1, y1):
    r = pcbnew.PCB_SHAPE(board)
    r.SetShape(pcbnew.SHAPE_T_RECT)
    r.SetStart(MM(x0, y0))
    r.SetEnd(MM(x1, y1))
    r.SetLayer(pcbnew.Edge_Cuts)
    r.SetWidth(pcbnew.FromMM(0.05))
    board.Add(r)


def plane(board, layer, n, x0, y0, x1, y1):
    """Copper zone, solid pad connection, not filled (the DRC refills it)."""
    z = pcbnew.ZONE(board)
    z.SetLayer(layer)
    z.SetNet(n)
    z.SetPadConnection(pcbnew.ZONE_CONNECTION_FULL)
    ol = z.Outline()
    ol.NewOutline()
    for x, y in [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]:
        ol.Append(pcbnew.FromMM(x), pcbnew.FromMM(y))
    board.Add(z)


def keepout(board, layers, pts, vias_allowed):
    k = pcbnew.ZONE(board)
    k.SetIsRuleArea(True)
    k.SetDoNotAllowZoneFills(True)
    k.SetDoNotAllowTracks(True)
    k.SetDoNotAllowVias(not vias_allowed)
    k.SetDoNotAllowPads(False)
    k.SetDoNotAllowFootprints(False)
    ls = pcbnew.LSET()
    for layer in layers:
        ls.AddLayer(layer)
    k.SetLayerSet(ls)
    ol = k.Outline()
    ol.NewOutline()
    for x, y in pts:
        ol.Append(pcbnew.FromMM(x), pcbnew.FromMM(y))
    board.Add(k)


def small(with_keepout=False):
    """2 layers, 40 x 30 mm: SOIC-8, five 0805, 1x4 header (THT); 7 nets; VCC and GND in the
    net class Power (0.5 mm, small.kicad_pro)."""
    b = pcbnew.BOARD()
    n = Nets(b)
    u1 = soic(b, 8, "U1", 22, 15)
    j1 = header(b, 4, "J1", 5, 11.19)
    r1 = r0805(b, "R1", 14, 7, 90)
    r2 = r0805(b, "R2", 14, 15)
    r3 = r0805(b, "R3", 31, 13, 90)
    r4 = r0805(b, "R4", 31, 21, 90)
    c1 = r0805(b, "C1", 22, 24)
    connect(n, "VCC", (j1, 1), (u1, 8), (c1, 1), (r1, 1))
    connect(n, "GND", (j1, 4), (u1, 4), (c1, 2), (r4, 2))
    connect(n, "IN", (j1, 2), (r2, 1))
    connect(n, "N1", (r2, 2), (u1, 2))
    connect(n, "OUT", (u1, 7), (r3, 1))
    connect(n, "OUT2", (r3, 2), (j1, 3))
    connect(n, "EN", (u1, 3), (r1, 2))
    connect(n, "FB", (u1, 6), (r4, 1))
    outline(b, 0, 0, 40, 30)
    if with_keepout:
        # Ring of keepout around R3 pad 1 (tracks and vias not allowed): OUT cannot reach it.
        x, y = pcbnew.ToMM(pad(r3, 1).GetPosition().x), pcbnew.ToMM(pad(r3, 1).GetPosition().y)
        keepout(b, [pcbnew.F_Cu, pcbnew.B_Cu],
                [(x - 1.6, y - 1.4), (x + 1.6, y - 1.4), (x + 1.6, y + 1.4), (x - 1.6, y + 1.4)],
                vias_allowed=False)
    return b


def dense():
    """2 layers, 64 x 48 mm: four SOIC-14, two SOIC-16, 24 x 0805, two 1x8 headers; nets drawn
    with a fixed seed between nearby pins."""
    rng = random.Random(107)
    b = pcbnew.BOARD()
    n = Nets(b)
    ics = []
    for k, (x, y, pins) in enumerate([(14, 12, 14), (32, 12, 16), (50, 12, 14),
                                      (14, 36, 16), (32, 36, 14), (50, 36, 14)]):
        ics.append(soic(b, pins, f"U{k + 1}", x, y))
    rs = []
    for k in range(24):
        col, row = k % 8, k // 8
        rs.append(r0805(b, f"R{k + 1}", 6 + 7.4 * col, 20 + 4 * row, 90))
    j1 = header(b, 8, "J1", 3, 4)
    j2 = header(b, 8, "J2", 61, 4)
    # Power: last pin VCC, middle pin GND of every IC.
    for u in ics:
        pins = len(u.Pads())
        connect(n, "VCC", (u, pins))
        connect(n, "GND", (u, pins // 2))
    connect(n, "VCC", (j1, 1), (j2, 1))
    connect(n, "GND", (j1, 8), (j2, 8))
    free = []
    for u in ics:
        pins = len(u.Pads())
        free += [(u, p) for p in range(1, pins + 1) if p not in (pins, pins // 2)]
    for r in rs:
        free += [(r, 1), (r, 2)]
    free += [(j1, p) for p in range(2, 8)] + [(j2, p) for p in range(2, 8)]

    def pos(item):
        p = pad(*item).GetPosition()
        return pcbnew.ToMM(p.x), pcbnew.ToMM(p.y)

    rng.shuffle(free)
    k = 0
    while len(free) >= 2:
        a = free.pop()
        ax, ay = pos(a)
        # nearest free pin of another footprint within 14 mm
        cand = sorted((abs(pos(f)[0] - ax) + abs(pos(f)[1] - ay), i)
                      for i, f in enumerate(free) if f[0] is not a[0])
        cand = [c for c in cand if c[0] < 14]
        if not cand:
            continue
        pick = cand[rng.randrange(min(3, len(cand)))][1]
        bpin = free.pop(pick)
        members = [a, bpin]
        if rng.random() < 0.15 and free:
            bx, by = pos(bpin)
            third = sorted((abs(pos(f)[0] - bx) + abs(pos(f)[1] - by), i)
                           for i, f in enumerate(free) if f[0] is not bpin[0])
            if third and third[0][0] < 10:
                members.append(free.pop(third[0][1]))
        k += 1
        connect(n, f"S{k}", *members)
    outline(b, 0, 0, 64, 48)
    return b


def four():
    """4 layers, 50 x 40 mm: In1.Cu GND plane, In2.Cu VCC plane (both blocked for tracks by
    four.lohuwika-layout.toml); three SOIC-14 and 12 x 0805, SMD only."""
    rng = random.Random(4107)
    b = pcbnew.BOARD()
    b.SetCopperLayerCount(4)
    n = Nets(b)
    ics = [soic(b, 14, f"U{k + 1}", 10 + 15 * k, 12) for k in range(3)]
    rs = [r0805(b, f"R{k + 1}", 6 + 6.5 * (k % 6), 26 + 6 * (k // 6), 90) for k in range(12)]
    for u in ics:
        connect(n, "VCC", (u, 14))
        connect(n, "GND", (u, 7))
    connect(n, "GND", (rs[0], 1), (rs[6], 1))
    connect(n, "VCC", (rs[5], 2), (rs[11], 2))
    free = [(u, p) for u in ics for p in range(1, 14) if p != 7]
    free += [(r, p) for r in rs for p in (1, 2) if (r, p) not in
             [(rs[0], 1), (rs[6], 1), (rs[5], 2), (rs[11], 2)]]
    rng.shuffle(free)
    k = 0
    while len(free) >= 2:
        a = free.pop()
        others = [i for i, f in enumerate(free) if f[0] is not a[0]]
        if not others:
            break
        k += 1
        connect(n, f"S{k}", a, free.pop(rng.choice(others[:4])))
    outline(b, 0, 0, 50, 40)
    plane(b, pcbnew.In1_Cu, n("GND"), 0.5, 0.5, 49.5, 39.5)
    plane(b, pcbnew.In2_Cu, n("VCC"), 0.5, 0.5, 49.5, 39.5)
    return b


def wall():
    """4 layers, 30 x 20 mm: net X from J1 (5, 10) to J2 (25, 10); a keepout wall on F.Cu and
    B.Cu (tracks not allowed, vias allowed) from x = 14 to 16 over the full height. X is only
    reachable through an inner layer."""
    b = pcbnew.BOARD()
    b.SetCopperLayerCount(4)
    n = Nets(b)
    for ref, x in [("J1", 5), ("J2", 25)]:
        fp = pcbnew.FOOTPRINT(b)
        fp.SetReference(ref)
        p = pcbnew.PAD(fp)
        p.SetNumber("1")
        p.SetAttribute(pcbnew.PAD_ATTRIB_SMD)
        p.SetShape(pcbnew.PADSTACK.ALL_LAYERS, pcbnew.PAD_SHAPE_RECT)
        p.SetSize(pcbnew.PADSTACK.ALL_LAYERS, MM(1.5, 1.5))
        p.SetLayerSet(p.SMDMask())
        fp.Add(p)
        fp.SetPosition(MM(x, 10))
        b.Add(fp)
        p.SetNet(n("X"))
    keepout(b, [pcbnew.F_Cu, pcbnew.B_Cu], [(14, 0), (16, 0), (16, 20), (14, 20)],
            vias_allowed=True)
    outline(b, 0, 0, 30, 20)
    return b


def corner():
    """2 layers, 20 x 20 mm: net X from J1 (5, 5) to J2 (15, 15), 0.15 mm track (corner.kicad_pro).
    A keepout (tracks and vias not allowed) points its corner at the straight diagonal track:
    0.074 mm from it, opposite the middle of the diagonal grid step from (10, 10) to
    (10.1, 10.1) at grid 0.1 mm. Below half the track width (0.075 mm): LoHuWiKa#125."""
    b = pcbnew.BOARD()
    n = Nets(b)
    for ref, x in [("J1", 5), ("J2", 15)]:
        fp = pcbnew.FOOTPRINT(b)
        fp.SetReference(ref)
        p = pcbnew.PAD(fp)
        p.SetNumber("1")
        p.SetAttribute(pcbnew.PAD_ATTRIB_SMD)
        p.SetShape(pcbnew.PADSTACK.ALL_LAYERS, pcbnew.PAD_SHAPE_RECT)
        p.SetSize(pcbnew.PADSTACK.ALL_LAYERS, MM(1.0, 1.0))
        p.SetLayerSet(p.SMDMask())
        fp.Add(p)
        fp.SetPosition(MM(x, x))
        b.Add(fp)
        p.SetNet(n("X"))
    d = 0.074 / 2 ** 0.5
    vx, vy = 10.05 + d, 10.05 - d
    keepout(b, [pcbnew.F_Cu, pcbnew.B_Cu], [(vx, vy - 3), (vx + 3, vy - 3), (vx + 3, vy), (vx, vy)],
            vias_allowed=False)
    outline(b, 0, 0, 20, 20)
    return b


def single_pad(board, nets, ref, x, y, net, w=1.0, h=1.2, tht_drill=None, pad_number="1"):
    """Footprint with one pad: SMD (w x h, F.Cu) or THT (round, w, drill tht_drill)."""
    fp = pcbnew.FOOTPRINT(board)
    fp.SetReference(ref)
    p = pcbnew.PAD(fp)
    p.SetNumber(pad_number)
    if tht_drill:
        p.SetAttribute(pcbnew.PAD_ATTRIB_PTH)
        p.SetShape(pcbnew.PADSTACK.ALL_LAYERS, pcbnew.PAD_SHAPE_CIRCLE)
        p.SetSize(pcbnew.PADSTACK.ALL_LAYERS, MM(w, w))
        p.SetDrillSize(MM(tht_drill, tht_drill))
        p.SetLayerSet(p.PTHMask())
    else:
        p.SetAttribute(pcbnew.PAD_ATTRIB_SMD)
        p.SetShape(pcbnew.PADSTACK.ALL_LAYERS, pcbnew.PAD_SHAPE_RECT)
        p.SetSize(pcbnew.PADSTACK.ALL_LAYERS, MM(w, h))
        p.SetLayerSet(p.SMDMask())
    fp.Add(p)
    fp.SetPosition(MM(x, y))
    board.Add(fp)
    if net:
        p.SetNet(nets(net))
    return fp


def two_pad(board, nets, ref, x, y, net1, net2):
    """0805-like part: two SMD pads 1.0 x 1.2 mm at x -/+ 0.95 mm on F.Cu."""
    fp = pcbnew.FOOTPRINT(board)
    fp.SetReference(ref)
    for number, dx, net in [("1", -0.95, net1), ("2", 0.95, net2)]:
        p = pcbnew.PAD(fp)
        p.SetNumber(number)
        p.SetAttribute(pcbnew.PAD_ATTRIB_SMD)
        p.SetShape(pcbnew.PADSTACK.ALL_LAYERS, pcbnew.PAD_SHAPE_RECT)
        p.SetSize(pcbnew.PADSTACK.ALL_LAYERS, MM(1.0, 1.2))
        p.SetLayerSet(p.SMDMask())
        p.SetPosition(MM(dx, 0))
        fp.Add(p)
    fp.SetPosition(MM(x, y))
    board.Add(fp)
    for p in fp.Pads():
        n = net1 if p.GetNumber() == "1" else net2
        if n:
            p.SetNet(nets(n))
    return fp


def track(board, nets, net, layer, *pts, width=0.25):
    for (x0, y0), (x1, y1) in zip(pts, pts[1:]):
        t = pcbnew.PCB_TRACK(board)
        t.SetStart(MM(x0, y0))
        t.SetEnd(MM(x1, y1))
        t.SetWidth(pcbnew.FromMM(width))
        t.SetLayer(layer)
        board.Add(t)
        t.SetNet(nets(net))


def via(board, nets, net, x, y, size=0.6, drill=0.3):
    v = pcbnew.PCB_VIA(board)
    v.SetViaType(pcbnew.VIATYPE_THROUGH)
    v.SetLayerPair(pcbnew.F_Cu, pcbnew.B_Cu)
    v.SetPosition(MM(x, y))
    v.SetWidth(pcbnew.FromMM(size))
    v.SetDrill(pcbnew.FromMM(drill))
    board.Add(v)
    v.SetNet(nets(net))


def post():
    """2 layers, 40 x 30 mm, for the post steps of LoHuWiKa#240: GND zone on F.Cu and B.Cu
    over the board (not filled); SMD parts with a GND pad; THT header with a GND pin; nets
    without a zone (VCC, N2, N3, SIG1, SIG2); SIG1 and SIG2 run side by side on F.Cu from
    x = 16.5 to 23.5 (centre lines 3.5 mm apart) and part at both ends."""
    b = pcbnew.BOARD()
    n = Nets(b)
    j1 = pcbnew.FOOTPRINT(b)
    j1.SetReference("J1")
    for k, net in enumerate(["VCC", "GND", None]):
        p = pcbnew.PAD(j1)
        p.SetNumber(str(k + 1))
        p.SetAttribute(pcbnew.PAD_ATTRIB_PTH)
        p.SetShape(pcbnew.PADSTACK.ALL_LAYERS, pcbnew.PAD_SHAPE_CIRCLE)
        p.SetSize(pcbnew.PADSTACK.ALL_LAYERS, MM(1.7, 1.7))
        p.SetDrillSize(MM(1.0, 1.0))
        p.SetLayerSet(p.PTHMask())
        p.SetPosition(MM(0, 2.54 * k))
        j1.Add(p)
    j1.SetPosition(MM(4, 6))
    b.Add(j1)
    for p in j1.Pads():
        net = {"1": "VCC", "2": "GND"}.get(p.GetNumber())
        if net:
            p.SetNet(n(net))
    two_pad(b, n, "C1", 9, 6, "VCC", "GND")
    two_pad(b, n, "C2", 9, 25, "N2", "GND")
    two_pad(b, n, "C3", 33, 6, "N3", "GND")
    two_pad(b, n, "C4", 33, 25, "GND", "GND")
    track(b, n, "VCC", pcbnew.F_Cu, (4, 6), (8.05, 6))
    single_pad(b, n, "TP1", 8, 14, "SIG1")
    single_pad(b, n, "TP2", 32, 14, "SIG1")
    single_pad(b, n, "TP3", 12, 22, "SIG2")
    single_pad(b, n, "TP4", 28, 22, "SIG2")
    track(b, n, "SIG1", pcbnew.F_Cu, (8, 14), (32, 14))
    track(b, n, "SIG2", pcbnew.F_Cu, (12, 22), (16.5, 17.5), (23.5, 17.5), (28, 22))
    outline(b, 0, 0, 40, 30)
    plane(b, pcbnew.F_Cu, n("GND"), 0.5, 0.5, 39.5, 29.5)
    plane(b, pcbnew.B_Cu, n("GND"), 0.5, 0.5, 39.5, 29.5)
    return b


def pullback():
    """2 layers, 40 x 30 mm, routed by hand, no zones: net A has a via in the middle of pad
    TP1, net B a via half on pad TP3; both go on B.Cu to a second via (not in a pad) and on
    F.Cu to TP2 / TP4. TP5 (net C) sits 2.5 mm above TP1."""
    b = pcbnew.BOARD()
    n = Nets(b)
    single_pad(b, n, "TP1", 10, 10, "A", 1.5, 1.5)
    single_pad(b, n, "TP2", 25, 14, "A")
    single_pad(b, n, "TP3", 10, 20, "B", 1.2, 1.2)
    single_pad(b, n, "TP4", 25, 24, "B")
    single_pad(b, n, "TP5", 10, 7.5, "C")
    via(b, n, "A", 10, 10)
    track(b, n, "A", pcbnew.B_Cu, (10, 10), (25, 10))
    via(b, n, "A", 25, 10)
    track(b, n, "A", pcbnew.F_Cu, (25, 10), (25, 14))
    via(b, n, "B", 10.3, 20)
    track(b, n, "B", pcbnew.B_Cu, (10.3, 20), (25, 20))
    via(b, n, "B", 25, 20)
    track(b, n, "B", pcbnew.F_Cu, (25, 20), (25, 24))
    outline(b, 0, 0, 40, 30)
    return b


def usb(partner=True, wall=False):
    """2 layers, 40 x 20 mm (LoHuWiKa#108): USB_P and USB_N from J1 (pads 0.5 mm apart, left)
    to U1 (pads 0.65 mm apart, right, 5 mm lower); VBUS and GND beside them; TP1 (GND) in the
    straight way. Net class USB: 0.2 mm tracks, 0.15 mm gap, less than the clearance of
    0.2 mm (usb.kicad_pro). `partner` False: no net USB_N.
    `wall`: a keepout for tracks on F.Cu over the full height, vias allowed."""
    b = pcbnew.BOARD()
    n = Nets(b)
    minus = "USB_N" if partner else None
    for k, net in enumerate(["VBUS", minus, "USB_P", "GND"]):
        single_pad(b, n, f"J{k + 1}", 5, 6 + 0.5 * k, net, 1.2, 0.28)
    for k, net in enumerate(["VBUS", minus, "USB_P", "GND"]):
        single_pad(b, n, f"U{k + 1}", 35, 11 + 0.65 * k, net, 1.4, 0.4)
    single_pad(b, n, "TP1", 20, 8.5, "GND", 2.0, 2.0)
    if wall:
        keepout(b, [pcbnew.F_Cu], [(26, 0), (28, 0), (28, 20), (26, 20)], vias_allowed=True)
    outline(b, 0, 0, 40, 20)
    return b


def bus(pitch=3.0):
    """2 layers (LoHuWiKa#108): nets D0 to D7, `pitch` mm apart, each straight from x = 5 to
    a pad at x = 45 - 1.5 k: lengths from 40 mm to 29.5 mm. 0.2 mm tracks."""
    b = pcbnew.BOARD()
    n = Nets(b)
    for k in range(8):
        y = 5 + pitch * k
        single_pad(b, n, f"A{k}", 5, y, f"D{k}", 0.8, 0.3)
        single_pad(b, n, f"B{k}", 45 - 1.5 * k, y, f"D{k}", 0.8, 0.3)
    outline(b, 0, 0, 50, 10 + 7 * pitch)
    return b


def project(name, classes, patterns, rules=None):
    """Minimal KiCad 10 project file with net classes."""
    data = {
        "meta": {"filename": name + ".kicad_pro", "version": 3},
        "net_settings": {
            "classes": classes,
            "meta": {"version": 4},
            "netclass_patterns": patterns,
        },
    }
    if rules:
        data["board"] = {"design_settings": {"rules": rules}}
    with open(name + ".kicad_pro", "w", encoding="utf-8") as f:
        json.dump(data, f, indent=2)
        f.write("\n")


def netclass(name, width, clearance=0.2, via=0.6, drill=0.3):
    return {"name": name, "clearance": clearance, "track_width": width,
            "via_diameter": via, "via_drill": drill, "priority": 0 if name != "Default" else 2147483647}


BOARDS = {
    "small": lambda: small(False),
    "small_keepout": lambda: small(True),
    "dense": dense,
    "four": four,
    "wall": wall,
    "corner": corner,
    "post": post,
    "pullback": pullback,
    "usb": usb,
    "usb_alone": lambda: usb(False),
    "usb_wall": lambda: usb(wall=True),
    "bus": bus,
    "bus_tight": lambda: bus(0.6),
}

if __name__ == "__main__":
    for name in sys.argv[1:] or list(BOARDS):
        board = BOARDS[name]()
        pcbnew.SaveBoard(name + ".kicad_pcb", board)
        if name in ("small", "small_keepout"):
            project(name, [netclass("Default", 0.2), netclass("Power", 0.5)],
                    [{"netclass": "Power", "pattern": "VCC"},
                     {"netclass": "Power", "pattern": "GND"}])
        if name == "corner":
            project(name, [netclass("Default", 0.15)], [], {"min_track_width": 0.15})
        if name.startswith("usb"):
            pair = netclass("USB", 0.2)
            pair.update(diff_pair_width=0.2, diff_pair_gap=0.15)
            project(name, [netclass("Default", 0.2), pair],
                    [{"netclass": "USB", "pattern": "USB_*"}])
        nets = {p.GetNetname() for f in board.GetFootprints() for p in f.Pads() if p.GetNetname()}
        print(name, len(list(board.GetFootprints())), "footprints,", len(nets), "nets")
