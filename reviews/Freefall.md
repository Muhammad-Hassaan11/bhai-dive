# Freefall feature review for Bhai

Reviewed the local MIT checkout at 9c899c0. [Repository](https://github.com/walidboulanouar/freefall/tree/9c899c0) · [File inventory](../FREEFALL-INVENTORY.csv)

## How much was reviewed

The automated inventory read all 1,398 tracked files. It counted 336,453 lines across 1,359 text files and classified 39 as binary. Symbols and interruption-related line counts are pattern matches, useful for navigation. Line counts include fixtures, generated data, docs and benchmark results. I read selected implementations and test cases in detail. This is a static review, neither a manual reading of every line nor a runtime certification. The earlier research note about queue.py moving was incorrect. It exists at src/freefall/tasks/queue.py.

| Area | Files | Text lines | Purpose |
|---|---:|---:|---|
| src | 128 | 46,179 | Python planning, decisions, providers, tasks and server |
| app | 273 | 52,527 | Swift macOS app, client and tests |
| clients | 138 | 53,795 | Rust Windows/Linux clients, protocol and partial brain port |
| tests | 725 | 105,933 | Unit, integration, recorded and simulated cases |
| benchmarks | 23 | 50,835 | Evaluation data |
| scripts | 48 | 20,270 | Build, packaging and evaluation support |

## What happens when you speak during work

Take the goal “Review 12 invoices and save a spreadsheet.” After invoice five, say “Also include tax.”

1. The planner route can put a plain user request at the end of the list. See [session.py](https://github.com/walidboulanouar/freefall/blob/9c899c0/src/freefall/server/session.py#L1518) and queue_next at line 1629. This is useful for a separate job. It does not guarantee the first five rows will be revisited to add tax. Requests from MCP, live delegation, instant commands and routines have different handling.
2. In [live/agent.py](https://github.com/walidboulanouar/freefall/blob/9c899c0/src/freefall/live/agent.py#L752), speaking over the full-duplex agent cancels outstanding tool tasks and can cut playback. It also tracks possible echoes. Spoken stop has a separate path. Cancelling an in-flight tool does not establish whether the target app already received the action.
3. Physical takeover follows another path. [brain/loop.py](https://github.com/walidboulanouar/freefall/blob/9c899c0/src/freefall/brain/loop.py#L5049) releases held input, waits for idle within the deadline, then asks for a fresh look. A stale plan or rejected command can replan immediately. A timeout can end the task.
4. The [SQLite store](https://github.com/walidboulanouar/freefall/blob/9c899c0/src/freefall/tasks/__init__.py) supports task IDs, notes, history and unfinished-task lookup. Its constructor defaults to in-memory storage. [TaskBook](https://github.com/walidboulanouar/freefall/blob/9c899c0/app/Sources/FreefallApp/AppState.swift#L63) associates updates with session and task IDs. A record of a task is insufficient to reconstruct which invoice fields were verified.
5. With Memory enabled, session.py maintains bounded context for follow-ups, including six earlier task requests and results and six Guide exchanges. This helps references like “that window.” It cannot substitute for a per-file record.

## Feature map

| User capability | How it works and where to inspect | Limitation for Bhai |
|---|---|---|
| Speak, type or provide audio | src/freefall/audio, live and server/session.py handle speech, partial transcripts and live events. Local Whisper and optional spoken replies are documented on Mac. | Separate Mac app functionality from Windows CLI support. |
| Use a local or hosted model | providers, first_model.py and catalog.py support model selection and compatible endpoints. README lists Ollama, LM Studio, vLLM, Gemini, Anthropic, OpenAI, OpenRouter and Codex sign-in. | A provider name alone does not establish vision, tool or duplex support. |
| See the screen | Capture and accessibility data identify targets. The Mac app can send changed frames and exclude apps. Windows uses window identity and UI Automation. | Window identity must be checked again after focus changes. |
| Give fast commands | instant.py handles common operations such as scroll, tab switching and key presses. commands.py parses streamed action lines. | A quick scroll must not replace a long-running assignment. |
| Plan and recheck | brain/loop.py, settle.py, planned_window.py and stream_guard.py handle changing UI and feedback. _verify_done at line 4999 asks for a completion decision and can retry a transient failure. | Model verdicts need stronger evidence for a saved report or submission. |
| Execute lists | tasks/queue.py skips checked Markdown items, runs open tasks in sequence and reports unstarted work. Questions, stops and failures can end a list early. | A checklist records task order, not the dependencies between output fields. |
| Repeat routines | tasks/routines.py builds portable steps from acknowledged actions. server/routines.py matches, replays and can hand off to planning. | A previously approved action may need fresh confirmation. |
| Choose control level | Dry-run previews, Guide explains and draws, Background targets a bound app, Drive uses real input where enabled. | The shared Windows/Linux CLI rejects Drive in this checkout. |
| Stop or take over | Windows hooks identify injected input, monitor physical activity and support double Escape. The core can release held input. | Stopping input must remain independent of the speech model. |
| Limit disclosure | clients/core consent, disclosure and privacy modules, permission checks, redaction and the Python safety gate restrict actions and sharing. | Private capture still exposes the selected app to the chosen provider. |
| Connect another agent | src/freefall/mcp exposes observe, run task, task status, list tasks, act, point, decide, stop and set mode. The brain uses a local WebSocket. | Preserve a single owner of desktop input. |
| Diagnose delays | telemetry.py and CLI replay/bench separate observation, transport, inference, dispatch, app response and feedback. | Avoid preserving sensitive document text in diagnostic logs. |

## Windows findings that affect the design

[runner.rs lines 78-92](https://github.com/walidboulanouar/freefall/blob/9c899c0/clients/core/src/runner.rs#L78) explicitly refuses Drive. The Windows implementation contains SendInput code, but the shared command-line entry point blocks it. Background requires a private target. [Windows client notes](https://github.com/walidboulanouar/freefall/blob/9c899c0/clients/windows/README.md) describe process creation time checks, restricted targets, focus protection and typed-text verification. A zero exit code may also indicate user stop or a connection check. Do not translate it directly into goal success.

The Mac app has a richer interface with a menu bar, companion, push-to-talk and on-screen guidance. Linux uses different X11 and Wayland backends, with different capture and stop mechanisms. The Rust workspace includes protocol, shared core, native clients and portions of grammar and safety. The full planning loop is Python. A Rust-only Bhai needs its own planner or an equivalent Rust implementation.

## Test evidence and outstanding questions

These are source tests inspected or located, not results of running the suite.

- [Duplex](https://github.com/walidboulanouar/freefall/blob/9c899c0/tests/test_live_duplex.py) covers speaking over playback, cancelling a running call, spoken stop and late calls.
- [Takeover](https://github.com/walidboulanouar/freefall/blob/9c899c0/tests/test_takeover_recovery.py) distinguishes rejection, replanning, user input and deadline exhaustion.
- [Lists](https://github.com/walidboulanouar/freefall/blob/9c899c0/tests/test_task_list.py) includes completed checklists and pending items. [Live](https://github.com/walidboulanouar/freefall/blob/9c899c0/tests/test_live.py) covers interrupted replies, denied calls and delegated jobs.
- Routine tests include replay confirmation. The macOS end-to-end fixtures include a queued Safari follow-up. These are not evidence of equivalent Windows behavior.
- I did not establish dedicated, end-to-end WhatsApp attachment retrieval, Office document editing or LMS submission verification. Generic desktop operation could attempt those workflows.

## Decisions to discuss before writing the Bhai specification

For the invoice example, keep one goal ID, add tax as a new requirement and mark only the missing tax fields for review. Preserve the other five rows' verified values. Save once all 12 rows satisfy the revised requirement and reopen the workbook to check it. If the interruption occurred during saving, inspect the existing file before repeating the write.

Test a status question, a scope change, an unrelated queued job, a pause, an explicit cancellation and a crash during save separately. The crucial distinction is whether the new speech changes the current output, asks a question or creates another job. Freefall offers useful examples for each layer, but this review did not establish that it reliably makes that distinction for an arbitrary spoken correction.

[All reviews](README.md) · [Shared test plan](Test-Plan.md)
