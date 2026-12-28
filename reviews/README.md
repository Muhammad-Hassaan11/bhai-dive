# Bhai | Desktop agent research

Start with the [shared test plan](Test-Plan.md). The central question is whether Bhai can change one requirement while preserving completed work.

## Local source reviews

- [DeskDive](DeskDive.md) covers cancellation and conversation memory.
- [Freefall](Freefall.md) covers task queues, recovery and platform limitations.
- [BUADive](BUADive.md) covers mid-task speech and the isolated routing experiment.

## Upstream documentation reviews

These are design studies. The eight projects below were not installed or benchmarked for this collection.

- [Microsoft UFO](Microsoft-UFO.md) — Finding the right Windows control
- [UI-TARS Desktop](UI-TARS-Desktop.md) — Visual interaction and target selection
- [Agent S](Agent-S.md) — Recovering a multi-step workflow
- [Browser Use](Browser-Use.md) — Visible browser research and downloads
- [Goose](Goose.md) — Tool integration and task ownership
- [Screenpipe](Screenpipe.md) — Finding earlier work without losing context
- [Moshi](Moshi.md) — Speaking and listening at the same time
- [LiveKit Agents](LiveKit-Agents.md) — Detecting when a spoken instruction is complete

The shared plan and proposed Rust designs describe intended behavior. For measured results, see the [BUADive test transcript](../BUADIVE-TESTS.txt).
