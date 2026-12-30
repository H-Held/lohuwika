# Getting started

From download to your first own simulation and your first CI run in about
15 minutes. Every command comes for Linux (`sh`) and Windows (PowerShell).
A test runs all of them on both systems (`crates/lohuwika-cli/tests/docs_commands.rs`).

## 1. Install

### From a release archive

Download from the GitHub release page of LoHuWiKa:

- Linux x86_64: `lohuwika-<version>-x86_64-unknown-linux-gnu.tar.gz`
- Windows x86_64: `lohuwika-<version>-x86_64-pc-windows-msvc.zip`
- `SHA256SUMS`: checksums of both archives

Each archive holds one folder `lohuwika-<version>-<target>/` with the program
`lohuwika` (`lohuwika.exe`), `examples/`, `library/` and the licence files. Unpack
it and work in that folder (here for version 0.1.0):

```sh install
sha256sum -c SHA256SUMS --ignore-missing
tar xzf lohuwika-0.1.0-x86_64-unknown-linux-gnu.tar.gz
cd lohuwika-0.1.0-x86_64-unknown-linux-gnu
export PATH="$PWD:$PATH"
```

```powershell install
(Get-FileHash lohuwika-0.1.0-x86_64-pc-windows-msvc.zip -Algorithm SHA256).Hash
Expand-Archive lohuwika-0.1.0-x86_64-pc-windows-msvc.zip -DestinationPath .
cd lohuwika-0.1.0-x86_64-pc-windows-msvc
$env:PATH = "$PWD;$env:PATH"
```

On Windows, compare the printed hash with the line of the `.zip` in
`SHA256SUMS` (case does not matter).

### From source

Needs Rust ([rustup.rs](https://rustup.rs)) and a linker:

- Linux: a C compiler as linker (`cc`, e.g. package `build-essential` or
  `gcc`).
- Windows x86_64: toolchain `stable-x86_64-pc-windows-msvc` (rustup:
  `rustup default stable-msvc`) and the Visual Studio Build Tools with the
  workload "Desktop development with C++" (it brings the MSVC linker
  `link.exe` and the Windows SDK). Without the workload the build stops with
  `linker 'link.exe' not found`.
- Windows with `stable-x86_64-pc-windows-gnu` is not supported: it also needs
  `dlltool` from MinGW-w64 and is not built in CI. Windows on ARM64 is not
  tested.

Check before the first build (prints `ok:` or `missing:` per line):

```sh install
if command -v rustup >/dev/null; then echo "ok: toolchain $(rustup show active-toolchain)"; else echo "missing: rustup (see rustup.rs)"; fi
if command -v cc >/dev/null; then echo "ok: linker cc"; else echo "missing: C compiler cc (package build-essential or gcc)"; fi
```

```powershell install
if ((Get-Command rustup -ErrorAction SilentlyContinue) -and ((rustup show active-toolchain) -match 'x86_64-pc-windows-msvc')) { "ok: toolchain msvc" } else { "missing: rustup with toolchain stable-x86_64-pc-windows-msvc (run: rustup default stable-msvc)" }
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
if ((Test-Path $vswhere) -and (& $vswhere -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath)) { "ok: MSVC Build Tools" } else { "missing: Visual Studio Build Tools, workload 'Desktop development with C++'" }
```

Then build in a clone of this repository:

```sh install
cargo build --release --locked -p lohuwika-cli
export PATH="$PWD/target/release:$PATH"
```

```powershell install
cargo build --release --locked -p lohuwika-cli
$env:PATH = "$PWD\target\release;$env:PATH"
```

The examples below run in the repository folder, which has the same
`examples/` folder as the archive.

Blocks marked `install` are not run by the test (they need the download or
cargo); the test puts the `lohuwika` it just built on the `PATH` instead.

### Check

```sh
lohuwika --version
```

```powershell
lohuwika --version
```

## 2. First run

`examples/rc-lowpass` is an RC low-pass (1 kOhm, 1 uF) with a 5 V step at
1 ms. Simulate it and write the waveforms to `rc.csv`:

```sh
lohuwika run examples/rc-lowpass/circuit.cir -o rc.csv
```

```powershell
lohuwika run examples/rc-lowpass/circuit.cir -o rc.csv
```

On the terminal (standard error) LoHuWiKa prints the measurements of the
netlist and their limits:

```text
name   | value     | unit | min     | max     | result
v_tau  | 3.16062   | V    | 3.13    | 3.19    | PASS
rise   | 0.0021972 | s    | 0.00217 | 0.00222 | PASS
vfinal | 4.99938   | V    | 4.99    | 5.01    | PASS
```

Exit code 0: the run worked and all checks pass.

## 3. Read the CSV

```sh
head -n 3 rc.csv
```

```powershell
Get-Content rc.csv -TotalCount 3
```

```text
time,v(in),v(out),i(v1)
0,0,0,0
1e-05,0,0,0
```

- `time` in s; one row per time step (steps are adaptive, so the spacing
  changes).
- `v(<node>)`: node voltage against ground (`0`) in V.
- `i(<source>)`: current through a voltage source in A, positive from its
  first node through the source to its second node. A source that delivers
  power has a negative current.

Open the file in a spreadsheet or plot it with any tool that reads CSV.

## 4. Change a value

Copy the example with a larger capacitor (2.2 uF instead of 1 uF) and run
it again:

```sh exit=3
sed 's/^C1 out 0 1u/C1 out 0 2.2u/' examples/rc-lowpass/circuit.cir > my-rc.cir
lohuwika run my-rc.cir -o my-rc.csv
```

```powershell exit=3
(Get-Content examples/rc-lowpass/circuit.cir) -replace '^C1 out 0 1u', 'C1 out 0 2.2u' | Set-Content my-rc.cir
lohuwika run my-rc.cir -o my-rc.csv
```

The CSV is written as before, but the circuit is slower now and misses its
limits:

```text
name   | value      | unit | min     | max     | result
v_tau  | 1.82632    | V    | 3.13    | 3.19    | FAIL
rise   | 0.00483389 | s    | 0.00217 | 0.00222 | FAIL
vfinal | 4.91638    | V    | 4.99    | 5.01    | FAIL
error E1001: 3 of 3 checks failed
```

Exit code 3 means: the simulation ran, at least one `.check` failed
(`exit=3` on the block: the test expects this code).

## 5. Your own measurement and check

A voltage divider, 12 V to about 3.8 V, with a measurement (`.meas`) and
its limits (`.check`):

```spice
* Divider with a check
V1 in 0 12
R1 in out 10k
R2 out 0 4.7k
.tran 1u 1m
.meas tran vout avg v(out)
.check vout min=3.7 max=3.9
.end
```

Save it as `divider.cir` and run it:

```sh
cat > divider.cir <<'EOF'
* Divider with a check
V1 in 0 12
R1 in out 10k
R2 out 0 4.7k
.tran 1u 1m
.meas tran vout avg v(out)
.check vout min=3.7 max=3.9
.end
EOF
lohuwika run divider.cir -o divider.csv
```

```powershell
@'
* Divider with a check
V1 in 0 12
R1 in out 10k
R2 out 0 4.7k
.tran 1u 1m
.meas tran vout avg v(out)
.check vout min=3.7 max=3.9
.end
'@ | Set-Content divider.cir
lohuwika run divider.cir -o divider.csv
```

```text
name | value   | unit | min | max | result
vout | 3.83673 | V    | 3.7 | 3.9 | PASS
```

All measurements (`max`, `min`, `avg`, `rms`, `pp`, `integ`, `find`,
`trig`/`targ`, `duty`) and the `.check` rules:
[api/measurements.md](api/measurements.md).

## 6. DC operating point

For a quick look at the DC voltages, use `.op` instead of `.tran`:

```sh
printf '* Divider, DC\nV1 in 0 12\nR1 in out 10k\nR2 out 0 4.7k\n.op\n.end\n' > divider-op.cir
lohuwika run divider-op.cir
```

```powershell
"* Divider, DC", "V1 in 0 12", "R1 in out 10k", "R2 out 0 4.7k", ".op", ".end" | Set-Content divider-op.cir
lohuwika run divider-op.cir
```

```text
name,value,unit
i(v1),-0.0008163265438,A
v(in),12,V
v(out),3.836734682,V
```

More: [api/operating-point.md](api/operating-point.md).

## 7. Run your circuits in CI

Report files for CI systems: JUnit XML and JSON.

```sh
lohuwika run divider.cir -o divider.csv --report junit divider.xml --report json divider.json
```

```powershell
lohuwika run divider.cir -o divider.csv --report junit divider.xml --report json divider.json
```

In GitHub Actions, the LoHuWiKa action downloads the release, runs every
netlist and fails the job when a check fails. Put your netlists into
`circuits/` and add `.github/workflows/circuits.yml` to your repository:

```yaml
name: circuits
on: [push, pull_request]
permissions:
  contents: read
jobs:
  test:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - id: lohuwika
        uses: H-Held/lohuwika@v0.1.0
        with:
          netlists: circuits/**/*.cir
      - if: always()
        uses: actions/upload-artifact@v4
        with:
          name: lohuwika-reports
          path: lohuwika-reports
```

Inputs, outputs, GitLab and exit codes: [ci.md](ci.md). Full workflow:
[examples/ci/github-workflow.yml](../examples/ci/github-workflow.yml).

## Next steps

- More examples (buck converter, LED PWM, op-amp): [examples/](../examples/README.md)
- Measurements and checks: [api/measurements.md](api/measurements.md)
- Coils in the copper of a KiCad board: [api/pcb-coils.md](api/pcb-coils.md)
- Library parts in a netlist: [api/library.md](api/library.md)
- Report files: [api/report.md](api/report.md)
- All options: `lohuwika --help`
