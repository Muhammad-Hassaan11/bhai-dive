# DeskDive | Desktop control and interruption

**Review basis** · Local source review · [Source repository](https://github.com/lymvista/DeskDive)

## What the project offers

DeskDive keeps microphone input, playback and desktop actions in one interactive session. In the local fork, speaking over the assistant can withdraw pending work, clear deferred commands and stop playback. The Gemini adapter can carry a bounded transcript forward and labels earlier conversation as handled.

## Where Bhai could go wrong

A missing click and a completed click can look identical after an interruption. If Bhai was saving a workbook, it must first look for the file or a confirmation dialog. The transcript cannot settle that question.

## Proposed Rust design for Bhai

Keep an action record with the expected result before dispatch. When speech begins, stop stale inputs and preserve the goal. On resumption, observe the target and mark the action confirmed, failed or uncertain before planning another write.

## Acceptance test

Interrupt Save As immediately after the click. Check that one workbook exists, that it opens with the requested rows and that Bhai never clicks Save a second time without checking.

## Further reading

The local fork includes custom changes. The links below point to the upstream base files, where line numbers and features may differ.

[Interruption handler](https://github.com/lymvista/DeskDive/blob/bea062db9e93bc136875e3a00cb411fd57bcabb8/src/control/owner/dialogue.rs#L391) · [Gemini memory](https://github.com/lymvista/DeskDive/blob/bea062db9e93bc136875e3a00cb411fd57bcabb8/src/models/brain/gemini_live.rs#L158) · [Bhai voice profile](../continuity.rs)

[All reviews](README.md) · [Shared test plan](Test-Plan.md)
