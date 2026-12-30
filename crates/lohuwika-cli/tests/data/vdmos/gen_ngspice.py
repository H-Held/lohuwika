# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""LoHuWiKa#221: ngspice reference of the VDMOS tests (tests/vdmos.rs).

Run in this folder: python gen_ngspice.py [<name> ...]
Needs the ngspice shared library, for example of KiCad 10. Its folder: env NGSPICE_BIN.
Each `<name>.cir` runs unchanged, only with tighter ngspice options (`EXTRA`), so that ngspice
stops on the curve. Commands: `run`, then the vectors are read with ngGet_Vec_Info.
gmin stays at its default 1e-12 S.
"""

import ctypes as C
import os
import re
import sys

BIN = os.environ.get("NGSPICE_BIN", r"C:\Program Files\KiCad\10.0\bin")
EXTRA = {
    "dc": ".options reltol=1e-9 vntol=1e-13 abstol=1e-16 itl1=1000 itl2=1000",
    "tran": ".options reltol=1e-6 vntol=1e-9 abstol=1e-12 chgtol=1e-18 trtol=1",
}
# Columns: header in the CSV, ngspice vector.
DECKS = {
    "output": ["v(d)", "v(g)", "i(vd)"],
    "output_p": ["v(d)", "v(g)", "i(vd)"],
    "transfer": ["v(d)", "v(g)", "i(vd)"],
    "leakage": ["v(d)", "v(g)", "i(vd)"],
    "gate_charge": ["time", "v(g)", "v(d)"],
}


class Vector(C.Structure):
    _fields_ = [
        ("name", C.c_char_p),
        ("type", C.c_int),
        ("flags", C.c_short),
        ("real", C.POINTER(C.c_double)),
        ("complex", C.c_void_p),
        ("length", C.c_int),
    ]


class Ngspice:
    def __init__(self):
        if hasattr(os, "add_dll_directory"):
            os.add_dll_directory(BIN)
        self.lib = C.CDLL(os.path.join(BIN, "ngspice.dll"))
        self.lines = []
        text = C.CFUNCTYPE(C.c_int, C.c_char_p, C.c_int, C.c_void_p)
        leave = C.CFUNCTYPE(C.c_int, C.c_int, C.c_bool, C.c_bool, C.c_int, C.c_void_p)
        # Kept alive as long as the library uses them.
        self.text = text(lambda s, *_: self.lines.append(s.decode("latin-1")) or 0)
        self.leave = leave(lambda *_: 0)
        self.lib.ngGet_Vec_Info.restype = C.POINTER(Vector)
        self.lib.ngSpice_Init(self.text, None, self.leave, None, None, None, None)

    def command(self, line):
        self.lines.clear()
        if self.lib.ngSpice_Command(line.encode()):
            sys.exit(f"{line}: " + "\n".join(self.lines))
        return list(self.lines)

    def load(self, deck):
        self.lines.clear()
        lines = [line.encode() for line in deck]
        array = (C.c_char_p * (len(lines) + 1))(*lines, None)
        bad = self.lib.ngSpice_Circ(array)
        messages = [m for m in self.lines if m.startswith("stderr")]
        if bad or messages:
            sys.exit("\n".join(messages))

    def vector(self, name):
        name = re.sub(r"^i\((.*)\)$", r"\1#branch", name)
        found = self.lib.ngGet_Vec_Info(name.encode())
        if not found:
            sys.exit(f"no vector {name}")
        return found.contents.real[: found.contents.length]


def main():
    ngspice = Ngspice()
    text = "\n".join(ngspice.command("version -f"))
    version = re.search(r"ngspice-\d+", text).group(0)
    built = re.search(r"Creation Date: (.*)", text).group(1)
    for name in sys.argv[1:] or DECKS:
        with open(f"{name}.cir", encoding="utf-8") as f:
            deck = f.read().splitlines()
        kind = "tran" if any(line.startswith(".tran") for line in deck) else "dc"
        kept = [line for line in deck if not line.startswith(".options")]
        ngspice.load([kept[0], EXTRA[kind], *kept[1:]])
        ngspice.command("run")
        columns = [ngspice.vector(c) for c in DECKS[name]]
        with open(f"{name}.ngspice.csv", "w", encoding="utf-8", newline="\n") as f:
            f.write(f"# {version} (shared library, built {built}), {name}.cir\n")
            f.write(f"# {EXTRA[kind]}\n")
            f.write("# python gen_ngspice.py\n")
            f.write(",".join(DECKS[name]) + "\n")
            for row in zip(*columns):
                f.write(",".join(f"{x:.12e}" for x in row) + "\n")
        ngspice.command("remcirc")


main()
