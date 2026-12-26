# Test data of LoHuWiKa#216

Used by `crates/lohuwika-cli/tests/charge.rs`. Not oracle data: the limits in `limits.txt` are
the ones of the ticket requirements (R3, R4, R5).

| File | Use |
|---|---|
| `lib/` | test parts: charges `q = c v`, `q = c0 v + k v^3`, `q = c abs(v)`, a B element `c ddt(v)`, a switch with gate charges |
| `lin.cir` | R4: linear capacitor and `q = c v` side by side |
| `cubic.cir` | R3: nonlinear charge, 100 periods |
| `miller.cir` | R5: Miller plateau of the switch with a constant gate current |
| `limits.txt` | limits of the checks |
