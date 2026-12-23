# 112 - Summary

- Result: `lohuwika run --live stdout|file:<path>|tcp:127.0.0.1:<port>` writes one JSON line per
  finished run of `--mc` or `.step` and running statistics. Docs: [live.md](../../../docs/api/live.md).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/112-monte-carlo-live-stream/PROGRESS.md` on the ticket branch, the
  commit before the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | with `--live stdout` the CSV is written only with `-o` | the eval wants the stream alone on standard output |
| 2026-12-22 | the first run is followed by statistics at once, then every 250 ms | short analyses end before 250 ms |
| 2026-12-22 | the last statistics use the function of `--mc` over the values in run order, the ones before Welford | R4 asks for equal numbers; the order in which runs end is random |
| 2026-12-22 | `seed` is the seed of the analysis | the runs share one generator; `--mc <run> --seed <seed>` gives the run again |
| 2026-12-22 | `margin` as a part of the allowed width | margins of checks with different units are comparable |
| 2026-12-22 | the program opens the port, a late reader gets up to 1023 earlier lines | the message of E1410 (port in use) says so; the reader learns the port only after the start |
| 2026-12-22 | `notice: live port <port>` | port 0 takes a free one |
| 2026-12-22 | queue of 1024 lines per reader; at the end 0.1 s per further line | the runs never wait, a normal reader still gets the last line |
| 2026-12-22 | `--wc` with `--live` gives E1412 | the ticket names `--mc` and `.step` only |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test live` (C1 to C15) | 9 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --lib` | 82 passed; 0 failed |
| C7 by hand: 20 000 runs with 60 values, reader that never reads, 3 pairs | 6.68, 6.61, 6.63 s against 6.22, 6.53, 6.53 s without a reader: median +1.5 % |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2386 passed 0 failed 16 ignored (batch of 098 105 112) |

## Test changes

None.

## Open points

- A very short analysis can end before a TCP reader connects. `stdout` and `file:` have every line.
- JSON of 60 values per run costs about 10 % for runs of 0.3 ms (measured under load of other
  programs).
- Not tested with Studio or KiCad (studio#022, eda#007).
