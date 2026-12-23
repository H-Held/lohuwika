# 156 - Co-simulation: endpoint that answers a late UART byte

- Status: in-progress
- Difficulty: hard (time of a byte that an early stop can still change)
- Task: SIL-01
- Requested by: cleanup LoHuWiKa#155
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/156-cosim-late-uart-byte-answered
- Merge into: dev
- Needs: none
- Related: 154, 155
- Decision: none
- Version impact: Z

## Goal

Case of 154 (byte 65 sent bit by bit, 115200 baud, from 50 us), one endpoint with
`checkpoint` that answers each received byte with an `edge`. Seen on `09cccba`:

- Answer at the time of the byte: the endpoint keeps 255, 65 is never sent. The
  notice says `(no checkpoint)`. Cause: the late speculative byte goes out at
  `t_acc`, the answer stops at the same time, and the engine does not compare an
  endpoint that stops at its own checkpoint.
- Answer 1 us, 100 ns, 10 ns later: byte right, but 23, 218, 2173 `uart`
  messages: every window is only as long as the delay. 1 ps: no end within 20 s.
  Same before 154.

Second gap, without `checkpoint`: an output event makes a frame bad or removes it
after the endpoint took its byte. The notice `UART byte sent before an output event
changed its frame` is missing.

## Requirements

- R1: An endpoint with `checkpoint` keeps exactly one byte per frame of the final
  engine run, also when it answers the byte at once.
- R2: The number of windows does not grow with a shorter answer time.
- R3: Without `checkpoint`: the notice also comes when the frame is bad or gone in
  the final run.
- R4: Cases of 154 without an answer: same bytes; a late byte may come one window
  later (as without `checkpoint`).

## Edge cases and errors

- Two endpoints, both orders, one or both with `checkpoint`.
- Frame complete only in the last window.

## Affected areas

- `crates/lohuwika-cosim/src/run.rs`, `docs/api/cosim.md`.

## Out of scope

- Protocol draft.

## Decisions and assumptions

- 2026-12-16: found by the review in 155, proven by runs.
- 2026-12-16: possible way: hold back a late byte of the open window with
  `checkpoint` too (assumed, not tried).
