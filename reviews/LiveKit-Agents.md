# LiveKit Agents | Detecting when a spoken instruction is complete

**Review basis** · Upstream documentation · [Source repository](https://github.com/livekit/agents)

## What the project offers

LiveKit Agents supports composing speech recognition, language models and speech synthesis as well as realtime models. Its semantic turn detection considers whether an utterance is complete. This is useful when silence occurs halfway through a command.

## Where Bhai could go wrong

A pause after “send the report to” is not enough information to choose a recipient. A partial transcript can also change from “submit” to “do not submit.” Waiting for every sentence to end can make emergency stops feel slow.

## Proposed Rust design for Bhai

Separate immediate stopping from ordinary turn completion. Allow partial speech to prepare a read-only lookup. Hold sends, uploads and edits until the instruction is stable and the target is clear. Preserve the report goal if the user asks a question mid-turn.

## Acceptance test

Say “send the report to,” pause, then say “actually, save a draft.” Verify that no message is sent. Repeat while Bhai is speaking and check that playback stops and the original report remains available.

## Further reading

[LiveKit voice agent documentation](https://docs.livekit.io/agents/)

[All reviews](README.md) · [Shared test plan](Test-Plan.md)
