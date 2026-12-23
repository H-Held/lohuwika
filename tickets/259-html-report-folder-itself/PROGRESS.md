# 259 - Progress

- Result: the HTML report shows no local folder when a message is about a folder of the command line itself.
- State: done, waits for the full run and the merge
- Version impact: Z

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | the folder of the netlist itself is `.` | an empty text would be hard to read |
| 2026-12-23 | a folder without a separator (`out`) is not replaced when it stands alone | it can be any word of the message, and it shows nothing private |

## Tests

- `the_folder_itself_is_shortened`, `other_folders_and_words_stay`, new case in `messages_show_no_local_folder` (fails without
  the fix).

## Test changes

None, only new tests and a new case.

## Open points

- Other absolute paths and the netlist text stay as they are, as documented.
