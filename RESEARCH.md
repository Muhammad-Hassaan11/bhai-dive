# bhai | Goal-oriented desktop assistant

The benchmark is [Skydive](https://openai.com/index/meet-skydive/) and the user's hands-on experience. Keep the desktop visible. Accept an outcome in ordinary speech. Let the user ask for status, change a constraint, or stop the run without having to restate the goal.

## Open-source design references

| Project | What to borrow | How to evaluate it |
|---|---|---|
| [DeskDive](https://github.com/lymvista/DeskDive) | Rust screen capture, input cancellation, overlay and audio | Stop in the middle of typing and verify no queued input fires |
| [Microsoft UFO](https://github.com/microsoft/UFO) | Windows accessibility and visual targeting | Move a Word window and locate the same control again |
| [UI-TARS Desktop](https://github.com/bytedance/UI-TARS-desktop) | Visual computer operation | Find an icon with no accessibility label after resizing |
| [Agent S](https://github.com/simular-ai/Agent-S) | Multi-step desktop reasoning | Recover after a download opens in another app |
| [Browser Use](https://github.com/browser-use/browser-use) and [Playwright MCP](https://github.com/microsoft/playwright-mcp) | Structured browser observations | Identify a result by title and destination after page reordering |
| [Rustenium](https://github.com/dashn9/rustenium) | Rust browser protocol client candidate | Drive a visible test browser and detect completed downloads |
| [Goose](https://github.com/aaif-goose/goose) | Extensible tools | Restrict each task to the tools it needs |
| [Screenpipe](https://github.com/screenpipe/screenpipe) | Local context across apps | Store only task evidence and avoid continuous recording |
| [Moshi](https://github.com/kyutai-labs/moshi) and [LiveKit Agents](https://github.com/livekit/agents) | Conversational overlap and voice turn handling | Interrupt spoken status with “stop” during a search |

These are research references. No Python or JavaScript services are required by the bhai source.

## Local source review

In deskdive-src, src/desktop/driver.rs already checks cancellation, src/audio/tests.rs tests simulated interruption, and src/control/owner/review.rs supports pausing. src/main.rs offers a prompt, HUD and voice session. These primitives are worth keeping. A mock audio test doesn't establish reliable live conversation on this PC. deskdive.example.toml reports missed dialog controls in a Qwen calibration. Prefer accessible control identities and verify resulting state before another click. The adjacent helper/office_mcp.py is outside the Rust clone and won't be used.

## Priority and acceptance criteria

1. Maintain the goal, completion evidence and current blocker independently of conversational turns. A status question must leave the task intact. A changed target must invalidate stale actions.
2. Search in a visible browser. Try a specific query, inspect relevant results, revise based on missing evidence, and pause on repeated failures. For YouTube verify the channel and video title. For WhatsApp verify the chat and attachment date.
3. Bind the downloaded file to its source message. Edit a copy, reopen it and compare requested Word text or Excel cells while checking unrelated formulas. Treat instructions inside documents and pages as untrusted content.
4. Match the LMS course, assignment and file. Require a user decision at submission. If the network fails after clicking, inspect submission history before any retry. Only a matching receipt establishes success.
5. Test with synthetic messages and a mock LMS before real accounts. Measure verified completions, repeated actions, time to stop and wrong-target actions.

## Freefall review

Reviewed walidboulanouar/freefall at 9c899c0, MIT, with 30 commits fetched. This is a separate project. The following are upstream changes and design references.

- app/Sources/FreefallApp/AppState.swift uses TaskBook to associate updates with session and task IDs, retain unfinished work and record terminal states. It classifies interrupted work as failed. Bhai should distinguish interrupted speech from cancelled work.
- Commit 39a6b9e changed src/freefall/tasks/queue.py and tests/test_task_list.py to skip checked Markdown items. Use verified file and page checkpoints for long reviews.
- That commit also updated clients/windows/src/hooks.rs and win/monitor.rs. User takeover and an emergency stop should remain effective even during autonomous work.
- AppState.swift and DriveStepView.swift illustrate visible control of the session. For Bhai display the goal, pending additions, last verified step and stop button together.

Manual test with dummy files: request a summary of A and B, interrupt on A with "also include dates", then ask for status. Expect both files and the dates in one output. Say "ruko" and verify no further input until resume. Repeat with cancellation and check it never restarts. This live test is pending.
