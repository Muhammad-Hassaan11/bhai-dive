# Moshi | Speaking and listening at the same time

**Review basis** · Upstream documentation · [Source repository](https://github.com/kyutai-labs/moshi)

## What the project offers

Moshi is a full-duplex speech and text dialogue model. Its Mimi codec supports streaming audio, and the repository includes a Rust backend. It is relevant to natural spoken overlap when the user interrupts a progress update.

## Where Bhai could go wrong

Stopping the assistant’s voice and cancelling the report are separate decisions. A user may start speaking because they want a date column added. Background speech or a short acknowledgment should not erase the assignment.

## Proposed Rust design for Bhai

Handle playback interruption immediately. Keep the goal and last confirmed action intact. Wait for a stable transcript before committing a change. Measure microphone-to-silence delay separately from the time required to resume useful work.

## Acceptance test

While Bhai reads a progress update, say “also include tax.” Repeat with a cough, a short acknowledgment and a clear stop. Record which inputs muted speech, modified the goal or stopped desktop actions. Test Urdu and English separately.

## Further reading

[Moshi paper](https://arxiv.org/abs/2410.00037)

[All reviews](README.md) · [Shared test plan](Test-Plan.md)
