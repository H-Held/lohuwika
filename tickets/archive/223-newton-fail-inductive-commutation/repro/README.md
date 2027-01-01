# Repro files

From the Lichtmodul v1.3 project (`Lichtmodul_v1.3/sim/mspice_lauf_2026-12-21/` and
`sim/mspice_bib/`, commit `6759f60` of the project repository), added by Henry's
order 2026-12-21. Licence of the part files and CSV: CC-BY-4.0, author
"Lichtmodul v1.3 Projektteam". Netlists unchanged; `lib/library.toml`: only the
dependency path now points to `library/` of this repository.

- `cir/`: netlists of the failing runs (plain versions, without the `grenzen.py` lines).
- `lib/`: project part library `lichtmodul-v13` (6 parts, LED curve CSV).
- `ERGEBNIS.md`: result notes of the run in German, with the ngspice values
  for comparison (ngspice `-b`, same netlists in the project).

Run from the repository root:

```sh
lohuwika run --library tickets/<this ticket>/repro/lib tickets/<this ticket>/repro/cir/<file>.cir -o out.csv
```

Check on 2026-12-21 with a local release build of `dev` from 2026-12-17:
`K4_off_30V.cir` exits 1 with
`Newton iteration failed; decrease max-step or relax tolerances (t=2.62683716e-14 s, dt=7.9e-17 s)`.
