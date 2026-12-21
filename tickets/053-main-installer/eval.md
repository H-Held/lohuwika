# 053 - Main installer - Eval

## Setup

Fresh Windows x64 VM and fresh Linux x64 VM, no network, no older LoHuWiKa.
Installer files copied onto the VM.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | Windows: run the installer, check emu and eda | `lohuwika`, Studio, emu and the eda installer step finish; Studio starts |
| C2 | R1 | positive | Linux: `install.sh --yes --with emu` | `lohuwika`, Studio and emu installed; `lohuwika --version` works |
| C3 | R1 | negative | install with emu unchecked | no emu file on disk; Studio says "emu is not installed" where it needs emu |
| C4 | R2 | negative | change one byte of a part file, install | stop, file named, nothing installed |
| C5 | R3 | positive | open `licenses/` and the source archive | licence text for every shipped part; GPL source complete; written offer present |
| C6 | R3 | negative | search installer and source archive for `lohuwika-rtl` | not found |
| C7 | R4 | negative | run the release job while the "Joint installer" row is open | job fails with `release blocked: OPEN_QUESTIONS "Joint installer" is not settled` |
| C8 | R5 | negative | installer with an emu whose protocol version LoHuWiKa does not support | plain-words message names both versions; install rolled back |
| C9 | R6 | positive | uninstall after C1 with a user project in the documents folder | every installed file gone; the project still there |
| C10 | R7 | positive | C1 and C2 with network disabled | both pass |
| C11 | R8 | positive | unattended install on both VMs | same files as C1 and C2 |
| C12 | R9 | positive | install as a user without admin rights | install and start work |
| C13 | R2 | positive | compare `parts.json` with the shipped files | every part listed with version and matching SHA-256 |
| C14 | R4 | positive | release job on a temporary copy without the "Joint installer" row | gate passes |
| C15 | R5 | positive | install with compatible emu | version check passes, install stays |
| C16 | R6 | negative | uninstall after adding a user library file and settings | both still there with the same SHA-256 |
| C17 | R7 | negative | one part file removed, network enabled, install | stop, file named, no connection attempt, nothing installed |
| C18 | R8 | negative | unattended install with `/S /COMPONENTS=emu` | no dialog, no eda file installed |
| C19 | R9 | negative | per-user install without admin rights, list created files | nothing outside the user profile |

## Required tests

- all, including `speed_medium`.

## Done when

- All checks pass on both VMs; Windows and Linux CI green.
- Not published while the "Joint installer" question is open (R4).
