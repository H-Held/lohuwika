# Trace log (`lohuwika-trace`)

Measures what tools return and what it costs: one JSON line per tool call.
Local files only, never sent anywhere. Off by default. No answer is ever
limited by the trace. Ticket: LoHuWiKa#045.

## Switch on

| Way | Example |
|---|---|
| Option before the command | `lohuwika --trace traces/ run rc.cir` (also `--trace=traces/`) |
| Environment | `LOHUWIKA_TRACE=traces/ lohuwika run rc.cir` |
| MCP server (later, LoHuWiKa#021) | `lohuwika-mcp serve --trace <dir>` |

- `--trace` wins over `LOHUWIKA_TRACE`. Empty `LOHUWIKA_TRACE` = off.
- When on, standard error gets one line: `trace on: <file>`.
- Directory created if missing. Not writable: warning
  `cannot write trace <path>: <reason>; trace off`, the command still runs and
  its result is unchanged. Same warning, once, if writing fails later.
- Optional config `<dir>/trace.toml`:

  ```toml
  store_results = true   # adds field "result" with the full answer; default false
  ```

  Lines not understood: warning, ignored.

## Files

- `<dir>/trace-<UTC date>-<pid>.jsonl`, e.g. `trace-2026-12-09-4711.jsonl`.
- New file per UTC day and process.
- No file over 100 MB (assumed): next part `trace-<date>-<pid>-2.jsonl`,
  `-3`, ... A single record larger than the limit gets its own file.
- Several clones of one `Trace` (threads) write to the same file; `seq` is
  unique per trace.

## Record

One JSON object per line, fields in this order:

| Field | Type | Meaning |
|---|---|---|
| `seq` | integer | 1, 2, ... per trace (process) |
| `t_start` | string | call start, UTC, ms: `2026-12-09T09:28:53.123Z` |
| `duration_ms` | number | wall time of the call, 3 decimals |
| `client` | string | `cli`, `mcp`, or the name of the MCP client if known |
| `tool` | string | tool name. CLI: the command (`run`, `trace stats`, `calc rc`, `version`, `help`); `usage` when an option in its place is refused |
| `args` | JSON | arguments, redacted (see below). CLI: argv after global options, as array |
| `args_bytes` | integer | bytes of the compact JSON of the arguments before redaction |
| `result_bytes` | integer | bytes of the answer. CLI: bytes on standard output |
| `result_tokens_est` | integer | `ceil(result_bytes / 4)`. **Estimate.** Good for trends, not exact |
| `detail` | string | `summary`, `full` or `none` (tool has no `detail` argument). CLI: the last `--detail` |
| `paged` | bool | answer is one page of a longer result |
| `error_code` | string or null | tool error code. CLI: `exit <code>` for exit codes other than 0 |
| `error_text` | string or null | first 200 characters of the error. CLI: standard error |
| `result` | string or null | only with `store_results = true`: the full answer, not redacted |

Example:

```json
{"seq":1,"t_start":"2026-12-09T09:34:49.055Z","duration_ms":7.241,"client":"cli","tool":"run","args":["run","rc.cir"],"args_bytes":16,"result_bytes":24480,"result_tokens_est":6120,"detail":"none","paged":false,"error_code":null,"error_text":null}
```

## Redaction

Applied to `args`, `error_code` and `error_text` before writing. Not to
`result` (opt-in; it is the full answer by intent).

- Values of keys named (case ignored) `token`, `password`, `secret`, `key`,
  `authorization`, `apikey`, `passwd`, `credentials`, or ending in `_`/`-`
  plus `token`, `password`, `secret`, `key` (e.g. `api_key`,
  `client-secret`): `"<redacted>"`, at any depth.
- String values that are credentials: starting with `Bearer `, `Basic `,
  `Authorization`, `ghp_`, `gho_`, `ghs_`, `ghu_`, `github_pat_`, `sk-`:
  `"<redacted>"`.
- Absolute paths below the user's home (`HOME`, else `USERPROFILE`):
  `~/...`, also inside longer texts. Not where the home path continues a longer path:
  after a letter, digit, `_`, `-`, `.`, `/` or `\`, `/tmp/home/al/x` stays. After `file://`,
  `\\?\`, `-I` and `-L` it is shortened. Full stops after it stay: `in /home/al.` gives `in ~.`,
  but `/home/al.old` is another name and stays.

Limit: a secret written as free text into an ordinary value (e.g. an error
message) is not found. Tools must not put secrets into arguments or error
texts.

## Rule for tools with large answers

Applies to every tool that can return much data (layout, board read,
simulation results), CLI and MCP:

1. **`detail` argument:** `summary` or `full`. `summary` gives counts, names
   and an overview. `full` gives everything. The tool documents its default.
2. **Paging only on request:** arguments `page` (from 1) and `page_size`.
   Without them the tool returns the complete answer. With them it sets
   `paged` in the trace and returns `page`, `page_size`, `total_items` and
   `next_page` (or null).
3. **Never cut silently.** If a tool shortens an answer for any reason, the
   answer contains `"truncated": true` and says how to get the rest (e.g.
   `"rest": "call again with page=2"` or `"use detail=full"`).
4. **No hard size limit.** Whole boards stay readable. The trace measures;
   `lohuwika trace stats` and `lohuwika trace compare` show where answers are
   too large.
5. The tool reports `detail` and `paged` to the trace (`Guard::detail`,
   `Guard::paged`).

## `lohuwika trace stats <file|dir> [--json] [--html <file>]`

Reads one trace file or every `*.jsonl` file of a directory.

- Per tool: calls, total and max `result_bytes`, estimated tokens, median
  `duration_ms`, error count. Sorted by total `result_bytes`.
- Top 10 largest answers.
- Repeated identical calls: same tool and same `args`, neighbours at most
  60 s apart (assumed), with count.
- Error loops: same tool and same `error_code` 3 or more times in a row.
- Corrupt line: warning `skipped corrupt line <n> in <file>`, rest is used.
- Exit codes: 0 report, 1 trace not readable or directory without
  `*.jsonl`, 2 invalid command line.

## `lohuwika trace compare <old> <new> [--json] [--html <file>] [--fail-above <percent>]`

Per tool: total and median `result_bytes` in both traces and their change in
percent. A tool in only one trace is listed as `new` or `gone`, no error.

- Without `--fail-above`: report only, exit 0. CI uses this mode (job
  summary), no hard limit.
- With `--fail-above <percent>`: exit 1 when total or median `result_bytes`
  of a tool in both traces grew more than `<percent>`; growth from 0 counts
  as infinite. One line per finding, e.g.
  `lohuwika: error: tool A grew +50 % in total result_bytes, more than --fail-above 20 %`.

## HTML page (`--html <file>`)

LoHuWiKa#075. Writes the report also as one HTML page; standard output and exit code stay the
same, also with `--json`.

- `stats`: the tables of the JSON answer, and bars (SVG) of the answer size and the median time
  per tool. Trace files appear with their name only.
- `compare`: one row per tool. A row that `--fail-above` reports is red.
- One file without scripts, links and network access. All texts of the trace are escaped.
- Trace without calls: the page says `no calls in trace`.
- Exit 1, nothing on standard output: `lohuwika: error E1013: cannot write <path>: <reason>`.
- Exit 2: `lohuwika: error: option --html needs a file name`.

The page holds the arguments of repeated calls and the error texts, redacted as above.

## API (Rust)

```rust
use lohuwika_trace::{Trace, TraceOptions, Detail};

let trace = Trace::open(dir, TraceOptions::new("mcp"))?;   // or Trace::off()
let mut call = trace.call("board_read", &args);           // args: &serde_json::Value
call.detail(Detail::Summary);
call.result(&answer);                                     // or call.result_bytes(n)
// call.error("E001", "text") on failure
drop(call);                                               // record written here
if let Some(w) = trace.take_warning() { eprintln!("{w}"); }
```

- `Trace` is `Clone + Send + Sync`. Off: `call` does no work and no
  allocation (test with a counting allocator).
- `lohuwika_trace::apply_config(dir, &mut opts)` reads `trace.toml`.
- `lohuwika_trace::stats::{load, stats, compare}` are the library side of the
  two commands.
