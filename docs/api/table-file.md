# Binary result file: `lohuwika run --format bin`

All rows of a transient run, packed without loss: about 43 % of 8 bytes per value
(geometric mean, long class of `scripts/bench/suite50`). Smaller and faster than CSV.

```sh
lohuwika run --format bin -o result.bin circuit.cir
lohuwika convert result.bin -o result.csv
```

`convert` writes exactly the CSV that `run` would have written. Without `-o` it goes to
standard output. It reads version 2 (below) and version 1 (`LHWKTAB1`, LoHuWiKa 0.x up to
#165).

## Smaller files (LoHuWiKa#165)

| Option | Effect |
|---|---|
| `--digits <n>` | `--format bin` only. Values keep at least `n` significant digits (6 to 17, default 17 = all bits). Time always exact. 9 digits: 18 % and 51 % of the size with 17 (two circuits measured). |
| `--save v(out),i(l1)` | Only time and these columns. In the netlist: `.save v(out) i(l1)`; `--save` wins. Measurements still see all signals. |
| `--thin <e>` | Drops rows that a straight line between the kept neighbours gives back within `e` x largest magnitude of the column + 1e-6. Peaks and edges stay. Off by default; stderr notice `--thin kept K of N rows`. |

| `--record checks` | Only time and the signals of the `.meas` lines (LoHuWiKa#195). The current of a resistor counts as its two node voltages. A measured net that a library part shorts to ground has its column with 0 (LoHuWiKa#321). Wins over `.save`, not with `--save`. |
| `--record on-fail` | With `.step`, `--mc`, `--wc`: only the rows of runs with a failed `.check` ([below](#only-failed-runs)). |
| `--record pre-post=<x>,<y>` | Of these runs only `x` rows before and `y` rows after the row where the check fails. Not with `--window`. |
| `--window <t1>,<t2>` | Only rows with `t1 <= time <= t2`, for example `--window 1m,2m`. Measurements and ratings still see the whole run. |

`--save`, `--thin`, `--record checks` and `--window` work for CSV as well. Unknown signal: exit 1,
`<file>:<line>: error: .save: unknown signal 'v(x)'` (or `--save: unknown signal`).

With `--record checks` and `--window` every row goes to the measurements and only the chosen part
is kept, so the rest needs no memory. Exception: `duty`, the figures of a spectrum and `.fft` need
the whole run (notice), as do `--cache`, `--reuse`, `--cosim`, `--power` and parts with
`[[power_states]]`; other library parts do not (LoHuWiKa#321). The file is then as small, the memory is not. A file with a part of the run is not
for `--reuse`.

| Code | Text (exit 2, nothing run) |
|---|---|
| E1071 | `lohuwika: error E1071: --record checks needs a .meas` |
| E1072 | `lohuwika: error E1072: --window needs t1 < t2 inside the .tran time` |
| E1075 | `lohuwika: error E1075: --record on-fail needs a .check` (also with `pre-post`) |
| E1076 | `lohuwika: error E1076: pre-post needs x + y > 0` |

- **E1071 explained:** without a measurement no signal is chosen. Use `--save`.
- **E1072 explained:** from 0 to the `tstop` of `.tran`. With `.step`, `--mc` and `--wc` the first
  run counts.

- **E1075 explained:** without a `.check` no run can fail. Add one, or use `--record all`.
- **E1076 explained:** `pre-post=0,0` leaves no row around the failure. Use for example `pre-post=100,100`.

## Only failed runs

LoHuWiKa#197. `--record on-fail` with `.step`, `--mc` or `--wc`. Passing runs count in the table and the
statistics but have no rows: when no run fails, the file has only the column names; with `-o <dir>/` a
passing run has no file, an old one is removed. A run that ends with an error has its error line as
always. Exceeded ratings alone are no failed check.

- A run keeps its rows until its end, at most 4 MiB. When a longer run has a failed check, it runs a
  second time with the same values: `notice: a check failed: the run is repeated to record all its
  rows`. More than 4 MiB of its rows wait in the temporary file.
- `pre-post`: the row of the failure and those around it, at most `x + y + 1`. The first check that
  fails counts, at the first row at which that is certain: `max`, `min`, `pp` and `i_peak` when the
  value leaves the limit, the others when their value is known or their window is over. `duty`, spectra,
  a value that stays undefined and a window up to `tstop`: the last row. No run is repeated.
- A net that a library part shorts to ground is 0 in every mode (LoHuWiKa#314).
- Runs with `duty`, spectra or parts with `[[power_states]]` hold all rows in RAM until their end.
- Without `.step`, `--mc`, `--wc`: `on-fail` writes the whole run, `pre-post` is refused (exit 2,
  `lohuwika: error: --record pre-post needs --mc, --wc or .step`).

## Many runs in one file

`--format bin` with `.step`, `--mc` or `--wc`: the columns of the CSV, first `step` or `run`, then the
values of the run, then its waveform. `convert` gives the CSV of the runs. A failed run has no rows
(its error is on standard error, exit 1); when every run fails, no file is written. Not with
`--digits`.

## Layout of version 2, little endian

| Offset | Type | Content |
|---|---|---|
| 0 | 8 bytes | magic `LHWKTAB2`, the last character is the format version |
| 8 | `u32` | number of columns `C`, time included |
| 12 | `u32` | length `H` of the header text, a multiple of 8 |
| 16 | `u32` | digits `n` of `--digits` (6 to 17) |
| 20 | `u32` | length `E` of the result text, 0 or a multiple of 8 (LoHuWiKa#166) |
| 24 | `H` bytes | CSV header line as UTF-8 without line end, padded with spaces |
| 24 + `H` | `E` bytes | if `E > 0`: `u64` FNV-1a 64 of the rest, then key and result text of the run, UTF-8, padded with spaces; no folders ([cache.md](cache.md#folders-in-the-files)) |
| 24 + `H` + `E` | blocks | until the end block |

Each block: `u32` rows `r`, `u32` byte count `b`, `u64` FNV-1a 64 of the `b` bytes, then the
`b` bytes. A block holds at most 4096 rows. The end block has `r = 0` and `b = 8`; its bytes are
the `u64` number of all rows. The file ends after it.

Packed bytes of a block: column by column (time first), the `r` residuals of the column in
groups of 32 (the last group may be shorter): one byte width `w` (0 to 64), then the group's
values with `w` bits each, lowest bit first, the last byte filled with zero bits. Value `i` of a
column is found from its residual:

1. Keep `m` bits of mantissa: 52 for time and for `n = 17`, else
   `ceil(n * 33219 / 10000) - 1`. Drop `d = 52 - m` bits.
2. Prediction `p` from the values `i - 1`, `i - 2`, `i - 3` of the column (time: against
   the row number 0, 1, 2, …; other columns: against the time): `0`, then the last value,
   then the straight line, from the fourth on quadratic (see the reader below for the exact
   order of the operations: only `+ - * /`, so every system gets the same bits).
3. `p` rounded to `m` bits, as an ordered integer `key(p)`; value = `unkey(key(p) + zag(residual))`,
   the sum wrapped to 64 bits (two's complement).

The reader in Python 3, standard library only:

```python
import struct

def key(x, d):
    b = struct.unpack("<Q", struct.pack("<d", x))[0]
    m = (b & (2**63 - 1)) >> d
    return -1 - m if b >> 63 else m

def unkey(k, d):
    b = (((-1 - k) << d) | 1 << 63) if k < 0 else k << d
    return struct.unpack("<d", struct.pack("<Q", b & (2**64 - 1)))[0]

def round_bits(x, m):
    if m >= 52 or x != x or abs(x) == float("inf"):
        return x
    d = 52 - m
    b = struct.unpack("<Q", struct.pack("<d", x))[0]
    return struct.unpack("<d", struct.pack("<Q", (b + (1 << (d - 1))) >> d << d))[0]

def predict(t, y, i):
    if i == 0:
        return 0.0
    if i == 1:
        return y[0]
    h = t[i - 1] - t[i - 2]
    if not h > 0.0:
        return y[i - 1]
    lin = y[i - 1] + (y[i - 1] - y[i - 2]) * ((t[i] - t[i - 1]) / h)
    if i == 2:
        return lin
    h2 = t[i - 2] - t[i - 3]
    if not h2 > 0.0:
        return lin
    dt = t[i] - t[i - 1]
    dd = ((y[i - 1] - y[i - 2]) / h - (y[i - 2] - y[i - 3]) / h2) / (h + h2)
    return lin + dd * dt * (dt + h)

def residuals(data, at, count):
    out = []
    while len(out) < count:
        w = data[at]; at += 1
        acc = n = 0
        for _ in range(min(32, count - len(out))):
            while n < w:
                acc |= data[at] << n; at += 1; n += 8
            out.append(acc & ((1 << w) - 1)); acc >>= w; n -= w
    return out, at

def read_table(path):
    raw = open(path, "rb").read()
    assert raw[:8] == b"LHWKTAB2"
    columns, head, digits = struct.unpack_from("<III", raw, 8)
    names = raw[24:24 + head].decode().rstrip().split(",")
    bits = 52 if digits >= 17 else -(-digits * 33219 // 10000) - 1
    extra = struct.unpack_from("<I", raw, 20)[0]
    rows, at = [], 24 + head + extra
    while True:
        r, size = struct.unpack_from("<II", raw, at)
        data, at = raw[at + 16:at + 16 + size], at + 16 + size
        if r == 0:
            return names, rows
        pos, cols = 0, []
        for j in range(columns):
            m = 52 if j == 0 else bits
            res, pos = residuals(data, pos, r)
            x = list(range(r)) if j == 0 else cols[0]
            y = []
            for i in range(r):
                p = key(round_bits(predict(x, y, i), m), 52 - m)
                z = res[i]
                k = (p + ((z >> 1) ^ -(z & 1)) + 2**63) % 2**64 - 2**63  # 64-bit wrap
                y.append(unkey(k, 52 - m))
            cols.append(y)
        rows.extend(zip(*cols))

names, rows = read_table("result.bin")
```

The Python reader is slow (about 1 MB/s) and skips the checksum check. For large files use
`lohuwika convert`.

## Layout of version 1

| Offset | Type | Content |
|---|---|---|
| 0 | 8 bytes | magic `LHWKTAB1` |
| 8 | `u64` | number of rows `R` |
| 16 | `u32` | number of columns `C`, time included |
| 20 | `u32` | length `H` of the header text, a multiple of 8 |
| 24 | `H` bytes | CSV header line as UTF-8 without line end, padded with spaces |
| 24 + `H` | `f64` x `R` x `C` | values row by row: time in s, voltages in V, currents in A |

## Memory during the run

Rows stay in RAM while they fit the RAM budget (`--max-ram`, default 60 % of the free RAM,
[transient.md](transient.md#ram-budget---max-ram), LoHuWiKa#194). Above it, blocks of about 1 MiB are packed the
same way (all bits) into a temporary file in `TMPDIR` (Windows: `TEMP`; Linux without
`TMPDIR`: `/var/tmp`, because `/tmp` is often in RAM). The file has no name in the folder and
vanishes with the process, also after Ctrl+C or a crash. If the folder is full, packed blocks
stay in RAM. If that runs out too: exit 1,
`<netlist>: error: out of memory for results at t = <t> s; use --save, --digits or --thin`.

A block the temporary file cannot give back (read error, file shortened) gives `NaN` in every
value of its rows; the run goes on, the other blocks stay unchanged (LoHuWiKa#186). Never zeros
or other numbers. No stop with an error: the rest of the result stays usable, and `NaN` marks
exactly the lost rows.

## Errors of `convert`

Exit code 1, an existing output file stays unchanged: `not a LoHuWiKa table file`,
`table file is damaged or incomplete`.
