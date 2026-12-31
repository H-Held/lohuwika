# 381 - Progress

State 2026-12-31: code, tests, docs done. Next: batch with 379, 102, 380, 378, full run, CI.

- R7: `Transient::time` stays at the last target after a failed step: LoHuWiKa#029 C14 wants that. A target before the last accepted step is E0350.
- R9 shown: 128 of 299 targets near 1000 s were passed by up to one step (`method=gear`, or step doubling with the trapezoid).
