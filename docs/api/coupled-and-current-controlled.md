# Coupled inductors (`K`) and current-controlled current sources (`F`)

Netlist lines of ngspice for mutual inductance and current mirrors. Ticket: LoHuWiKa#331.

```spice
transformer and current mirror
V1 a 0 pulse(0 1 1u 10n 10n 5u 20u)
La a 0 10u
Lv b 0 10u
R1 b 0 50
K1 La Lv 0.2
V2 c 0 1
Vs c m 0
R2 m 0 1k
F1 0 d Vs 2
R3 d 0 1k
.tran 10n 20u
.end
```

```text
K<name> <inductor1> <inductor2> <k>      M = k * sqrt(L1 * L2), -1 < k < 1
F<name> <n+> <n-> <vsense> <gain>        current gain * i(vsense) from n+ through the source to n-
```

## `K`

- Couples two `L` elements of the netlist: `v1 = L1 di1/dt + M di2/dt`, `v2 = M di1/dt + L2 di2/dt`.
- The first node of each inductor is the dotted end. A negative `k` couples inversely.
- `.tran`, `.ac`, `.op`, `.dc` and `.noise`. In the operating point inductors are shorts, so `K`
  changes nothing there.
- The inductors may come after the `K` line. Inside a subcircuit `K` names the inductors of the same
  subcircuit. At top level an inductor of an instance has its flattened name, for example `L.x1.La`.
- `k` may be a parameter: `K1 La Lv {kc}`, also with `.step`.
- One pair per line. For three windings write three lines (`K12`, `K13`, `K23`). The program does not
  check that the couplings of more than two windings fit together (positive definite inductance
  matrix); ngspice does not check this either.
- `|k| = 1` is refused: the inductance matrix would be singular. Use 0.9999 for an almost ideal
  transformer.
- Library parts with `coupling` ([library.md](library.md)) are the other way to couple windings. Their
  saturation is LoHuWiKa#328.

## `F`

- `<vsense>` is an independent voltage source `V` of the netlist, usually `0 V` as an ammeter. Its
  current flows from its first node through the source to its second node.
- `.tran`, `.ac`, `.op`, `.dc` and `.noise`; it runs on the compiled and on the general solver.
- The source may come after the `F` line. `gain` may be a parameter.
- Not supported: the `poly(...)` form (`element type not supported` report), `H` (current-controlled
  voltage source).

## Errors

All errors stop before the run with exit code 1. Each line has file and line:
`<file>:<line>: error <code>: <element>: <text>`.

| Code | Text | When |
|---|---|---|
| E1450 | `<k>: coupling factor '<text>' is not a number` | `K1 La Lv abc` |
| E1451 | `<k>: coupling factor <k> must be above -1 and below 1` | `K1 La Lv 1.5`, also `1` and `-1` |
| E1452 | `<k>: no inductor '<name>' in the netlist` | the name is unknown or is no `L` |
| E1453 | `<k>: inductor '<name>' is named twice` | `K1 La La 0.2` |
| E1454 | `<k>: inductors '<a>' and '<b>' are coupled already by <k0>` | two `K` lines for the same pair |
| E1455 | `<k>: expected two inductors and a coupling factor` | fewer words |
| E1456 | `<k>: <n> inductors in one K line; only two are supported, write one K line per pair` | `K1 La Lb Lc 0.5` (LTspice form) |
| E1457 | `<f>: no voltage source '<name>' in the netlist` | the name is unknown or is no `V` |
| E1458 | `<f>: gain '<text>' is not a number` | `F1 0 b Vs x2` |
| E1459 | `<f>: expected two nodes, a voltage source and a gain` | a word is missing or too many |

Explained:

- **E1450, E1458:** the value must be a SPICE number or a `{...}` expression of parameters.
- **E1451:** a coupling of 1 or more would make the windings store negative energy or none at all.
- **E1452, E1457:** `K` couples only netlist inductors, `F` senses only the current of a netlist voltage
  source. Add a `0 V` source in series to sense another current.
- **E1453, E1454:** an inductor is not coupled with itself, and one pair has one coupling.
- **E1455, E1456, E1459:** the line does not have the form above.
