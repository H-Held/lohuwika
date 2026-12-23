# 105 - Summary

- Result: `lohuwika emi` measures the conducted emissions of a finished run like a receiver of band B
  (peak, quasi-peak, average) and compares them with CISPR 32 A and B, CISPR 25 class 5 or an own file.
  Parts `generic_lisn_50uh` and `generic_lisn_5uh`, example `emi-buck`.
  Docs: [emi.md](../../../docs/api/emi.md).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/105-conducted-emissions/PROGRESS.md` on the ticket branch, the
  commit before the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | envelope behind a Gaussian filter per tuned frequency, detectors on the envelope | R3 asks for the time signal, not the magnitude of a spectrum |
| 2026-12-22 | the quasi-peak capacitor charges only while the carrier is above its voltage | this model meets the pulse response of band B within 0.7 dB; a plain first-order charge is up to 2.6 dB off |
| 2026-12-22 | `--period` gives the settled reading, solved directly instead of over 1 s | same value as a run of 1 s (test), in a fraction of a second |
| 2026-12-22 | shortest run without period 0.45 ms (4 / RBW) | the filter needs this to settle and to be left again |
| 2026-12-22 | a level above the limit ends with exit code 3 | as a failed `.check`; the ticket names no code |
| 2026-12-22 | `no limit` and `not available` are no verdict and do not fail | the ticket wants the other detectors to run; the output names them |
| 2026-12-22 | network and receiver are one part, supply without impedance | one part per line; the filter towards the mains does not matter for an ideal supply |
| 2026-12-22 | choke of 50 uH beside the 1 Ohm of the 5 uH network | without it the supply would drop with the load current (assumed) |
| 2026-12-22 | E1353 (period), E1354 (limit file), E1355 (no result file) | faults the ticket does not name, inside its reserved range |
| 2026-12-22 | example of 12 V with CISPR 25 class 5 | a converter on a vehicle supply fits the DC input of the example |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test emi` (C1 to C17) | 13 passed; 0 failed |
| `cargo test --release -p lohuwika-core --lib emi` | 5 passed; 0 failed |
| `cargo test --release -p lohuwika-core --test emi` (1 s as it is against the period) | 1 passed; 0 failed |
| `lohuwika-libcheck check library` | 43 files, 0 errors, 0 warnings |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2386 passed 0 failed 16 ignored (batch of 098 105 112) |

## Test changes

None.

## Open points

- The standards were not opened. Limits: CISPR 32 and the peak values of CISPR 25 from two secondary
  sources, `qp` and `avg` of CISPR 25 from one. Pulse response of band B: from memory of secondary
  sources; the value at 100 Hz agrees with CISPR 16-1-1 amendment 2 (public preview) within 0.5 dB.
- Not compared with a real receiver.
- A run of 1 s without `--period` takes about half a minute on 8 threads.
- C13 shorts the choke only; the capacitors stay and the improvement is below 20 dB.
