# 210 - Progress

Updated: 2026-12-22 UTC

## State

- Worktree from `origin/dev` `db6aece` (lock 210).
- `cargo-mutants` 27.1.0 installed (`cargo install --locked`). Latest stable on crates.io
  (2026-06-02). Licence MIT: crate metadata `license = "MIT"` and `LICENSE` in
  github.com/sourcefrog/cargo-mutants.
- `cargo mutants --list -p <crate>` counts (`db6aece`):

| Crate | Mutants |
|---|---|
| lohuwika-core | 8145 |
| lohuwika-spice | 3607 |
| lohuwika-cli | 3453 |
| lohuwika-libformat | 2049 |
| lohuwika-libcheck | 155 |
| lohuwika-math | 2119 |
| lohuwika-layout | 3315 |
| lohuwika-trace | 396 |
| lohuwika-route | 1821 |
| lohuwika-cosim | 878 |
| total | 25938 |

## Next step

- Measure build and whole-workspace test time per mutant, then estimate run time.

## Decisions and assumptions

- 2026-12-22: pin `cargo-mutants` 27.1.0: latest stable release, MIT.

## Tests

| Command | Result (summary line) |
|---|---|

## Test changes

None.

## Open problems
