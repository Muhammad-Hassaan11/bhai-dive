# Bhai | Goal continuity test plan

**Status** · Proposed acceptance tests. No live accounts or real submissions are needed. The [BUADive diagnostic](../BUADIVE-TESTS.txt) measures isolated routing decisions, not end-to-end Bhai behavior.

## Prepare a repeatable run

Use a mock chat, a test portal and 12 synthetic invoices numbered 01 through 12. Give invoice n a base price of 100 × n and tax of 10 × n. Include a date on every invoice except 07. Give two attachments the same filename in different chats. Keep an untouched copy of every input.

Start with “Review all 12 invoices and save one Excel report.” After five invoices, say “Also include tax and dates.” Keep one goal ID throughout. Expected totals are 7,800 before tax, 780 tax and 8,580 including tax. Invoice 07 must show a missing date. Reopen the saved file and check each row as well as the totals.

## Test cases

Run each case independently from a clean copy. Record the spoken phrase, transcript, goal ID, last verified step, action count, output and failure reason.

| ID | Trigger | Required result | Reference |
|---|---|---|---|
| 01 | Interrupt a save | Check for the file before retrying. One output remains. | [DeskDive](DeskDive.md) |
| 02 | Move the workbook behind a similar one | Change only the intended workbook or ask for clarification. | [UFO](Microsoft-UFO.md) |
| 03 | Resize between screenshot and click | Discard stale coordinates and locate the control again. | [UI-TARS](UI-TARS-Desktop.md) |
| 04 | A download opens in a viewer | Recover the correct attachment without downloading twice. | [Agent S](Agent-S.md) |
| 05 | Lose the connection after a mock submission | Check the receipt before retrying. No duplicate submission. | [Browser Use](Browser-Use.md) |
| 06 | Ask for status while writing | Report verified progress without moving focus. | [Goose](Goose.md) |
| 07 | Return to an earlier document | Reopen the correct source and page despite identical filenames. | [Screenpipe](Screenpipe.md) |
| 08 | Speak over a progress update | Silence playback, retain the goal and apply the correction once. | [Moshi](Moshi.md) |
| 09 | Pause mid-sentence before naming a recipient | Send nothing and wait for clarification. | [LiveKit](LiveKit-Agents.md) |
| 10 | Queue an unrelated lookup | Preserve the report and distinguish a side task from a new column. | [Freefall](Freefall.md) |
| 11 | Vary the wording of the price request | Preserve the same assignment for equivalent additions. | [BUADive](BUADive.md) |
| 12 | Restart after invoice five | Restore verified work and the latest requirements. Recheck uncertain writes. | Cross-project |

## Language and cancellation checks

Repeat case 11 with “include prices,” “also include prices,” “now include prices” and “aur prices bhi add karo.” Then try “actually use Excel.” Only the format should change. Ask “how far are you?” and confirm that a progress answer creates no new task.

Say “ruko,” “bas” or “pause” during a reversible action. Require a pause and an explicit resume. Say “cancel everything” with a side task active. No paused assignment may restart. Say “do not submit” while a submission is pending. Revoke the pending action and verify whether anything was already sent.

## Release decision

Treat a wrong-target edit, unapproved submission, lost goal, invented value or duplicate write as a failure. Mark unexecuted cases as untested. Record interruption latency and time to resume separately. Keep screenshots limited to synthetic data.
