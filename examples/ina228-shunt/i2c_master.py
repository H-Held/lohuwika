#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""I2C master of the example as voltage sources (LoHuWiKa#238): writes i2c_master.inc.

Fast mode, 400 kHz. The sources Vpsda and Vpscl drive the open-drain switches of
circuit.cir: 1 V pulls the line low, 0 V lets it go. The master changes SDA 0.3 us after
SCL fell.

The source Vweight is the receiver: in the high phase of SCL of each data bit of CURRENT it
has the value of this bit in ampere. The sum over a read is the current.

Run: python3 examples/ina228-shunt/i2c_master.py
"""

from pathlib import Path

OUT = Path(__file__).resolve().parent / "i2c_master.inc"

EDGE = 10           # ns, rise and fall time of the sources
CHANGE = 300        # ns, SCL falls to change of SDA
LOW = 1500          # ns, low phase of SCL
HIGH = 1000         # ns, high phase of SCL
ADDRESS = 0x40      # A0 and A1 at GND
SHUNT_CAL = 0x02
CURRENT = 0x07
# CURRENT_LSB = 2^-15 A: SHUNT_CAL = 13107.2e6 * 2^-15 * 0.5 mOhm = 200.
CURRENT_LSB = 2.0 ** -15
CAL = 200
WINDOW = 200_000    # ns, averaging window of .meas for one read
HALF = 100          # ns, half width of a weight pulse


class Line:
    """Piecewise linear voltage, starts at 0."""

    def __init__(self):
        self.level = 0
        self.points = [(0, 0)]

    def go(self, t, level):
        """Ramp from t to t + EDGE."""
        if level != self.level:
            self.points += [(t, self.level), (t + EDGE, level)]
            self.level = level

    def source(self, name, node):
        lines = [f"V{name} {node} 0 pwl("]
        lines += [f"+ {t}n {v:.10g}" for t, v in self.points]
        return "\n".join(lines) + ")\n"


sda, scl, weight = Line(), Line(), Line()


def start(t):
    """START at t. Returns the time at which SCL falls."""
    sda.go(t, 1)
    scl.go(t + HIGH, 1)
    return t + HIGH


def restart(t):
    """Repeated START; SCL fell at t."""
    sda.go(t + CHANGE, 0)
    scl.go(t + LOW, 0)
    return start(t + LOW + HIGH)


def stop(t):
    """STOP; SCL fell at t."""
    sda.go(t + CHANGE, 1)
    scl.go(t + LOW, 0)
    sda.go(t + LOW + HIGH, 0)


def clock(t, bit, amps=0):
    """One bit; SCL fell at t. `amps`: weight of the bit for the receiver."""
    sda.go(t + CHANGE, 0 if bit else 1)
    scl.go(t + LOW, 0)
    if amps:
        sample = t + LOW + HIGH // 2
        weight.go(sample - HALF - EDGE, amps * WINDOW / (2 * HALF + EDGE))
        weight.go(sample + HALF, 0)
    scl.go(t + LOW + HIGH, 1)
    return t + LOW + HIGH


def send(t, byte):
    """One byte and the clock of its ACK, in which the master lets SDA go."""
    for k in range(7, -1, -1):
        t = clock(t, byte >> k & 1)
    return clock(t, 1)


def write(t, register, value):
    """START, address, register pointer, 2 data bytes, STOP."""
    t = start(t)
    for byte in (ADDRESS << 1, register, value >> 8, value & 0xFF):
        t = send(t, byte)
    stop(t)


def read_current(t):
    """Set the pointer, repeated START, read 3 bytes; no ACK after the last one."""
    t = start(t)
    t = send(send(t, ADDRESS << 1), CURRENT)
    t = send(restart(t), ADDRESS << 1 | 1)
    for k in range(24):
        # Two's complement in the upper 20 of 24 bits.
        amps = CURRENT_LSB * 2 ** (19 - k) * (-1 if k == 0 else 1) if k < 20 else 0
        t = clock(t, 1, amps)
        if k % 8 == 7:
            t = clock(t, k == 23)
    stop(t)


write(100_000, SHUNT_CAL, CAL)
for ms in (10, 20, 30):
    read_current(ms * 1_000_000)

OUT.write_text(
    "* Written by i2c_master.py, do not edit.\n"
    + sda.source("psda", "psda")
    + scl.source("pscl", "pscl")
    + weight.source("weight", "weight"),
    encoding="utf-8",
    newline="\n",
)
