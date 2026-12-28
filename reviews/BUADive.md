# BUADive and the interrupted report

[Upstream snapshot fca26c6](https://github.com/AliSharjeell/BUADive/tree/fca26c6) · [Inventory](../BUADIVE-INVENTORY.csv) · [Test transcript](../BUADIVE-TESTS.txt)

## Decision for Bhai

Adopt BUADive's separate user events, incremental speech, reversible interruptions and focus checks. Keep the authoritative goal and its success criteria in Bhai. A new utterance can revise one requirement without replacing the assignment. Keep a separate record of the evidence for each requirement. This is the gap that matters most for multi-file work.

The inventory scanned 154 tracked files, including 148 text files with 65,035 lines and six binary files. This includes documentation, tests and lockfiles. I reviewed the main execution paths and tested selected functions. I did not manually read every line, build the entire application, exercise a microphone, use a real account or benchmark desktop speed.

## Experiment

Starting goal for each case was “Review all files and save a report.” The second instruction used the same session and a fresh final utterance. These are results from the routing, plan revision, speech signal and cumulative merge functions. These are intermediate decisions. The controller, model and current screen can still affect the final action.

| Follow-up | Observed decision | Why it matters |
|---|---|---|
| also include prices | Appended, no plan revision | The existing goal survives. Previously reviewed files may still need a price check. |
| include prices | Interrupt | The same requirement can become a temporary side task. |
| now include prices | Replace | The original task is not pushed onto the paused stack by this transition. |
| also search for prices | Interrupt | A dependency becomes a separate goal. Results need to flow back into the report. |
| actually use Excel | Hold signal, same route, merged text becomes “actually use Excel” | A format correction can erase the visible assignment text even though other context may survive. |
| how far are you | Interrupt | Other exact phrases such as “what's left” have a local status handler. |
| do not submit it | Interrupt | A prohibition needs to invalidate pending submission immediately. This test did not perform a submission. |
| but do not submit it | Same goal, plan revision | Adding one word changes the dispatch decision. |
| pause, ruko, bas | Each routed as an interruption with ordinary speech signal | Do not rely on these phrases as emergency stops in this implementation. |
| aur prices bhi add karo | Interrupt | Roman Urdu additions need explicit testing. |
| stop | Stop signal and stop transition | Preserve an independent emergency control. |
| cancel the previous task | Drop previous | A targeted cancellation can spare the current task. |
| scratch that, open Word | Replace | Useful when the user explicitly abandons the earlier work. |

The [agenda](https://github.com/AliSharjeell/BUADive/blob/fca26c6/crates/buadive-agent/src/agenda.rs#L102) uses phrase lists. “now” is a replacement prefix. Unknown instructions default to interruption. [Plan revision](https://github.com/AliSharjeell/BUADive/blob/fca26c6/crates/buadive-agent/src/agenda.rs#L78) uses another list. The [merge function](https://github.com/AliSharjeell/BUADive/blob/fca26c6/crates/buadive-agent/src/harness.rs#L3757) clears its saved prefix for explicit corrections including “actually”. The three decisions therefore need to be tested together. A same-task route alone cannot demonstrate continuity.

### Test method and limits

I ran 21 existing unit tests plus one diagnostic experiment covering 16 inputs with Rust 1.101.0. The checkout pins 1.99.1. The isolated harness imported agenda.rs, steerer.rs and russian.rs. It included the event definitions and methods from steer.rs lines 8–305 and merge helpers from harness.rs lines 3757–3837. Serialization attributes were omitted, timestamps replaced with unit values and the window type stubbed. The experiment prints decisions, it does not assert that every decision is desirable. No changes were made to the clone. The generated test source is in bhai/target/bua_probe.rs and can be rebuilt from bhai with rustc --edition 2024 --test target/bua_probe.rs -o target/bua_probe.exe. Run the resulting executable with --nocapture --test-threads=1. The target directory is disposable.

The [Windows interruption test](https://github.com/AliSharjeell/BUADive/blob/fca26c6/crates/buadive-agent/tests/interruptions.rs#L42) is ignored by default and requires a sandbox executable, isolated profile and scripted provider. It includes nested, discard, stop, quota and malformed-response scenarios. It was not run. The diagnostic does not measure races, delayed UI events, ASR accuracy or whether an interrupted tool already changed a file.

## From speech to an action

1. [Capture](https://github.com/AliSharjeell/BUADive/blob/fca26c6/crates/buadive-voice/src/capture.rs#L732) handles partial and final transcripts, cancellation and echo checks. Audio support includes resampling, a ring buffer, voice activity detection, a speaker profile and a native recognizer interface. The [steerer](https://github.com/AliSharjeell/BUADive/blob/fca26c6/crates/buadive-voice/src/steerer.rs) can send incremental text, defer incomplete requests and classify stop or hold. The three-word pattern is adaptive. A partial sentence should only authorize reversible preparation.
2. [SteerEvent](https://github.com/AliSharjeell/BUADive/blob/fca26c6/crates/buadive-core/src/steer.rs#L46) carries source, session, utterance, revision, text and clause information. Voice and typed events qualify as user intent. A UI change saying “scratch that” cannot directly replace a goal through the agenda router. That distinction is useful for pages and documents containing instructions.
3. [Controller](https://github.com/AliSharjeell/BUADive/blob/fca26c6/crates/buadive-agent/src/controller.rs#L90) handles selected commands locally and ranks UI candidates. Exact status queries can read the task record. Other work proceeds through the planner. [TaskRecord](https://github.com/AliSharjeell/BUADive/blob/fca26c6/crates/buadive-agent/src/task_record.rs#L181) merges repeated versions by utterance identity and records target, draft, effects and verification. An incoming older revision deserves a regression test because ingest_utterance updates text even when the stored revision number is higher.
4. [Harness](https://github.com/AliSharjeell/BUADive/blob/fca26c6/crates/buadive-agent/src/harness.rs#L625) handles stop, drop previous/original, discard, finish, interrupt and replace. Interrupt saves input, committed prefix, recent actions, last result, window, verification state and round. Nested interruptions resume newest first. Replacement does not save the current goal. The saved fields do not include a complete per-file checklist.
5. [Resume](https://github.com/AliSharjeell/BUADive/blob/fca26c6/crates/buadive-agent/src/harness.rs#L700) checks window handle, process name and title before refocusing. This helps avoid switching to an unrelated recycled handle. A renamed document can also fail this match. Recheck document identity, chat recipient and current contents before taking another action.
6. [Dispatch gate](https://github.com/AliSharjeell/BUADive/blob/fca26c6/crates/buadive-agent/src/gate.rs#L152) checks action identity, readiness, navigation freshness and target constraints. The harness checks revision changes while streaming and again around execution. A stale plan should be dropped even if the model later returns a complete response. An action ID alone cannot prove that a previous save or upload failed.
7. [Memory](https://github.com/AliSharjeell/BUADive/blob/fca26c6/crates/buadive-core/src/memory.rs) supports saved notes, session turns, search, recent visits and compact context. The harness prepares provider context at turn seven and rolls over at ten. These counts apply to the provider session logic. Recent history, a paused task stack and a crash-safe record of completed files solve different problems.

## Scope by Rust crate

| Crate | Files / lines | Capabilities and boundaries |
|---|---:|---|
| buadive-agent | 29 / 19,162 | Planning, local controls, interruptions, action dispatch, verification, search, drawing and simulated scenarios. |
| buadive-app | 24 / 11,588 | Companion, status overlay, configuration, setup, confirmations and MCP tools for observation, action, lens, status and stop. |
| buadive-core | 10 / 4,107 | Config, events, traces, memory, network state and Russian command interpretation. |
| buadive-cursor | 26 / 7,324 | Input, clipboard, screenshot, selection lens, annotations, numbered targets, files and app discovery. |
| buadive-providers | 15 / 7,820 | CLI and API model connections, discovery, readiness, streamed responses and decisions. The companion lists local Ollama and LM Studio endpoints. |
| buadive-uia | 12 / 5,075 | Windows accessibility, Chromium handling, UI snapshots and change watching. |
| buadive-voice | 12 / 4,420 | Local speech pipeline, correction, speaker filtering, incremental steering and speech feedback controls. Rust bindings still require external native components and model files. |

## What the feature names do not establish

- [File preview](https://github.com/AliSharjeell/BUADive/blob/fca26c6/crates/buadive-cursor/src/apps.rs#L252) reads the full byte buffer, decodes it as lossy UTF-8 and returns at most 4,000 characters. This is unsuitable as a complete Word or Excel reader. A successful preview can omit the very row needed for the report.
- [Verification helpers](https://github.com/AliSharjeell/BUADive/blob/fca26c6/crates/buadive-agent/src/verify.rs) cover YouTube, WhatsApp, fields, launch effects and drawing changes. I found named WhatsApp and YouTube checks in [arena replays](https://github.com/AliSharjeell/BUADive/blob/fca26c6/crates/buadive-agent/src/arena.rs), without corresponding direct calls in the main harness. A simulated chat-ready check does not verify a downloaded attachment, its author or its contents.
- [Speech output guard](https://github.com/AliSharjeell/BUADive/blob/fca26c6/crates/buadive-voice/src/speech_out.rs) supports echo suppression and interruption. I found cancellation and echo checks in capture, but did not establish a complete spoken-reply path from the guard. Full-duplex spoken responses require a separate live test.
- [Execution](https://github.com/AliSharjeell/BUADive/blob/fca26c6/crates/buadive-agent/src/executor.rs#L45) includes visible interaction, tab switching, clicks, typing, scrolling, dragging, watching, highlights and screenshots. These are building blocks. I found no verified end-to-end pipeline for the user's WhatsApp, Office and LMS workflow.

## Comparison and proposed tests before specification

DeskDive provides the desktop and Gemini session currently used by Bhai. Freefall demonstrates queued tasks and takeover recovery. BUADive is most directly relevant to revisions and interrupted side tasks. Bhai currently launches DeskDive and supplies standing instructions. It does not own the live event stream. Changing prompt wording alone cannot enforce the following behavior.

| Scenario | Observable pass condition |
|---|---|
| Review 12 files. After five, add prices. | One report and one goal. Revisit the first five only for missing prices. All 12 have a price or a documented reason it is missing. |
| Ask “how far are you?” while scrolling. | Answer from verified counts, preserve the file and page, continue without duplicating work. |
| Change Word output to Excel. | Keep analysis and sources, change only the output requirement. |
| Ask for a separate lookup and then another. | Restore the right document after each side task and link any needed lookup result to the report. |
| Say “ruko”, “bas” or “pause”. | Block further dispatch immediately, keep the goal and resume only on a clear instruction. |
| Say “do not submit” during preparation. | Revoke pending submission permission. If a request was already sent, check the receipt and report uncertainty without retrying. |
| Crash after saving or uploading. | Reopen the file or check submission history before repeating the operation. |
| Reconnect a model or receive a delayed transcript. | Ignore older revisions and restore the latest goal, exclusions, progress and pending approvals. |

These are proposed tests for discussion, not claims about implemented Bhai behavior.

[All reviews](README.md) · [Shared test plan](Test-Plan.md)
