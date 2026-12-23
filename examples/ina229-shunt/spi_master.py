#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""SPI master of the example as voltage sources (LoHuWiKa#099): writes spi_master.inc.

SPI mode 1, 1 MHz: SDI changes on the rising edge of SCLK, both sides sample on the
falling edge. Frame: address (6 bits), 0, read bit, then the data, MSB first.

The source Vweight is the receiver: around each sampling edge of a data bit of CURRENT it
has the value of this bit in ampere. The sum over a frame is the current.

Run: python3 examples/ina229-shunt/spi_master.py
"""

from pathlib import Path

OUT = Path(__file__).resolve().parent / "spi_master.inc"

HIGH = 3.3          # V
BIT = 1000          # ns, clock period
EDGE = 10           # ns, rise and fall time
SHUNT_CAL = 0x02
CURRENT = 0x07
# CURRENT_LSB = 2^-15 A: SHUNT_CAL = 13107.2e6 * 2^-15 * 0.5 mOhm = 200.
CURRENT_LSB = 2.0 ** -15
CAL = 200
WINDOW = 25_000     # ns, averaging window of .meas for one read
HALF = 100          # ns, half width of a weight pulse


class Line:
    """Piecewise linear voltage, starts at `level`."""

    def __init__(self, level):
        self.level = level
        self.points = [(0, level)]

    def go(self, t, level):
        """Ramp from t to t + EDGE."""
        if level != self.level:
            self.points += [(t, self.level), (t + EDGE, level)]
            self.level = level

    def source(self, name, node):
        lines = [f"V{name} {node} 0 pwl("]
        lines += [f"+ {t}n {v:.10g}" for t, v in self.points]
        return "\n".join(lines) + ")\n"


cs, sclk, sdi, weight = Line(HIGH), Line(0), Line(0), Line(0)


def frame(start, address, read, data, bits):
    """One frame; CS falls at `start` (ns)."""
    word = (address << 2 | read) << bits | data
    count = 8 + bits
    cs.go(start, 0)
    for k in range(count):
        t = start + (k + 1) * BIT
        sclk.go(t, HIGH)
        sdi.go(t, HIGH if word >> (count - 1 - k) & 1 else 0)
        sample = t + BIT // 2
        # CURRENT: two's complement in the upper 20 of 24 bits.
        if read and 8 <= k < 28:
            amps = CURRENT_LSB * 2 ** (27 - k) * (-1 if k == 8 else 1)
            weight.go(sample - HALF - EDGE, amps * WINDOW / (2 * HALF + EDGE))
            weight.go(sample + HALF, 0)
        sclk.go(sample, 0)
    end = start + (count + 1) * BIT
    sdi.go(end, 0)
    cs.go(end, HIGH)


frame(100_000, SHUNT_CAL, 0, CAL, 16)
for ms in (10, 20, 30):
    frame(ms * 1_000_000, CURRENT, 1, 0, 24)

OUT.write_text(
    "* Written by spi_master.py, do not edit.\n"
    + cs.source("cs", "cs")
    + sclk.source("sclk", "sclk")
    + sdi.source("sdi", "sdi")
    + weight.source("weight", "weight"),
    encoding="utf-8",
    newline="\n",
)
