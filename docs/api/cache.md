# Stored results: `run --cache` and `run --reuse`

A repeated run takes the values of an earlier one if nothing that decides them changed
(LoHuWiKa#166). The engine is deterministic: a stored result has the same bits as a new run, so
CSV, binary file, measurements, warnings and exit code are the same.

```sh
lohuwika run --cache circuit.cir            # stored result, else simulate and store
lohuwika run --format bin -o old.bin circuit.cir
lohuwika run --reuse old.bin circuit.cir    # this result, if it fits
lohuwika cache info [circuit.cir]
lohuwika cache clear [circuit.cir]
```

Off by default. Per project in `<netlist stem>.lohuwika.toml`:

```toml
[simulation]
cache = true                 # like --cache; --no-cache wins
cache_min_seconds = 1        # shorter runs are not stored (default 1); time without the cache lookup
cache_max_megabytes = 500    # lower limit than the default
cache_dir = "results-cache"  # relative to this file; other files in it are left alone
threads = 4                  # cores of one run, or "auto" (docs/api/timing.md); --threads wins
max_ram = "8G"               # RAM for the results, or "auto" (docs/api/transient.md); --max-ram wins
```

## Messages on standard error

| Text | When |
|---|---|
| `cache: hit, result of 2026-12-18 01:23:45 UTC` | the stored result is used |
| `cache: stored` | the run was stored |
| `cache: miss, changed: <line>` | an entry of the same netlist file exists; the first line of the key that differs |
| `cache: off for co-simulation`, `cache: off for --power`, `cache: off for --steady`, `cache: off for --record none`, `cache: off without .tran` | these runs are never stored |
| `lohuwika: warning W1460: cache entry damaged, simulated again` | the entry fails its checksums; it is deleted |
| `lohuwika: warning W1461: cache not writable: <reason>` | the run succeeds without storing |
| `lohuwika: error E1460: stored result does not fit: changed: <line>` | `--reuse` with a file of another circuit or other settings; exit 1, no output file |
| `lohuwika: error E1461: result file has no circuit information` | `--reuse` with a version 1 file or one written with `--save` or `.save`, `--digits`, `--thin` or a `.tran` start above 0, or of a circuit with a library part whose inner columns are not in the file (then use `--cache`); exit 1 |
| `lohuwika: error: --reuse needs a .tran analysis and excludes --cosim and --power` | `--reuse` without `.tran`, or with `--cosim` or `--power`; exit 1 |

## What decides a hit

The key is one text, compared completely (the file name holds only its hash, so two circuits
with the same hash never share a result):

- logical netlist lines after includes, without comments, title and repeated spaces; not in
  it: `.meas`, `.measure`, `.check`, `.save`, `.print`, `.plot`, `.probe`, `.width`, `.title`,
  `.end`; the [pin currents](measurements.md#pin-currents) they ask for are in it;
- the [board](pcb-coils.md) of a `.board` line and its config, by checksum (LoHuWiKa#178);
- every file below the part library folders (`--library`), by checksum; directory links in
  them are not followed (like the part globs of the library loader);
- every file the library loader reads outside these folders, by checksum: manifests, part
  files and data files of `[[dependencies]]`, each file once (LoHuWiKa#188). Libraries without
  such files keep their key text. Entries stored before LoHuWiKa#188 with such a dependency, or
  with a directory link in a library folder, are misses once;
- all solver settings after command line and netlist (stop, steps, tolerances, method, fast
  level), the `.tran` start and the [temperature](temperature.md) (entries stored before
  LoHuWiKa#218 are misses once);
- version of LoHuWiKa and a checksum of the running program: another build never takes the
  result of an older one. The program file is read on every run that builds a key (about
  5 ms for 40 MB), no checksum is stored. Entries and files stored before LoHuWiKa#227 are
  misses once: another checksum, and another build anyway.

Not in it: thread count, output file and format, `--save`, `--thin`, `--digits`. Changed
measurements are computed from the stored waveforms.

A binary file of a run with a `.tran` start above 0 has no key: it lacks the rows before the
start, but measurements use them, so `--reuse` would give other values (LoHuWiKa#187). Run
without the start, or use `--cache`: entries keep all rows.

## Folders in the files

LoHuWiKa#270. People share result files, so `run --format bin -o` writes no folder of the netlist or of the
libraries. An entry of the cache keeps them: it stays with the user.

| Part | Entry of the cache | File of `run --format bin` |
|---|---|---|
| first line of the key | `lohuwika result key 1` | `lohuwika result key 2` |
| file of a library | `<path> <checksum>` | `<file name> <checksum> <hash of the path>` |
| netlist in the result text | full path | file name |

- The hash (FNV-1a 64) keeps the rule of `--reuse`: a library in another folder does not fit (E1460, with the
  whole path of the first file that differs), a netlist in another folder does. The path cannot be read from the
  hash, but somebody who guesses the whole path can check the guess.
- `--reuse` takes both forms. Files written before keep their folders: write them again before you share them.
- The key still holds the lines of the netlist, as they are.

## Where and how much

- Folder: `LOHUWIKA_CACHE_DIR`, else `$XDG_CACHE_HOME/lohuwika` or `~/.cache/lohuwika`
  (Linux), `~/Library/Caches/lohuwika` (macOS), `%LOCALAPPDATA%\lohuwika\cache` (Windows).
  The key holds the netlist, so entries are for the user only. Nothing leaves the machine.
  - Linux and macOS: new entries have mode 600, whatever the umask. A folder LoHuWiKa
    creates gets mode 700. An existing folder (for example `LOHUWIKA_CACHE_DIR`) keeps its
    rights. Entries written before LoHuWiKa#189 keep their rights until replaced.
  - Windows: no own rights. Entries inherit the ACL of the folder. The default folder under
    `%LOCALAPPDATA%` is in the user's profile, readable by the user (and administrators)
    only. Another folder: its rights are the user's choice.
- Entries are binary tables ([table-file.md](table-file.md)) with all rows and all bits, plus
  key and counters of the run. Written under a temporary name and renamed at the end: two
  processes with the same circuit leave one complete entry.
- Lookup reads only the head of an entry: fixed part, header, key text with its checksum
  (LoHuWiKa#191). The blocks are read and checked once, only for a fitting key, while the rows
  are loaded; several blocks at a time (`--threads`). With `--save` or `.save` and without
  measurements only the saved columns are unpacked, the check still covers every byte
  (LoHuWiKa#226). A damaged block of a fitting entry gives W1460 (`--reuse`: the damaged-file
  error); an entry with another key gives the miss line (`--reuse`: E1460), also if a block
  of it is damaged.
- Limit: 2 GB or 10 % of the free disk, the smaller one. The entries used longest ago go first.
- Not stored: runs below `cache_min_seconds` and results that would load slower than the run
  took (reading at 300 MB/s assumed). Both use the simulation time, without the cache lookup.
