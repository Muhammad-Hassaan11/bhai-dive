# Bhai | Software requirements specification

Draft 0.1 for review · Windows desktop · [User stories](01-user-stories.md)

## Purpose and boundaries

Bhai helps one person accomplish a goal across visible desktop applications through speech or text. The primary acceptance case is a user changing a report while it is being prepared. **The user's goal survives a conversation turn, a model change and an application restart.** A change to one requirement preserves unrelated verified work.

The existing [prototype](../README.md) launches DeskDive and passes instructions to a model. It does not enforce the controls below. This document specifies future behavior. “Shall” identifies a release requirement for the assigned milestone. Numerical thresholds and delivery order are proposed defaults for review.

| Scope | Delivery boundary |
|---|---|
| M1 · Goal continuity | Windows desktop, visible activity, typed and spoken interaction, local inference, optional Gemini, durable progress, safe interruption and a verified Excel report from the synthetic invoice fixture. |
| M2 · Connected workflows | Visible browser research, WhatsApp attachment retrieval, general Word and Excel editing and one configured LMS workflow. M1 protections apply throughout. |
| Deferred | Other operating systems, unattended submissions, background monitoring outside an active session, arbitrary scripts and general support for every LMS or Office feature. |

**Implementation constraint.** Bhai application logic, interface, adapters and automated tests shall be written in Rust. Windows APIs, model files and external inference services are dependencies. The finished application shall operate without the reference repositories, their executables or Python helpers. No cloud account shall be required for local operation.

## Goal and action model

A **goal** is the requested outcome and its acceptance conditions. A **revision** changes requirements within a goal. A **step** is one planned unit of work. An **action** is one attempted operation against an identified target. **Evidence** is an observed result such as a reopened row, file identity or matching receipt.

| Record | Minimum persisted fields |
|---|---|
| Goal | Stable ID, parent ID if any, revision, outcome, scope, success conditions, exclusions, state and reason |
| Requirement | ID, revision, requested value, affected inputs and dependencies |
| Input | Source identity, version or fingerprint, location, coverage by page, sheet or section, missing values |
| Step | Goal and revision, prerequisites, target, expected observation, state, attempts and last verified position |
| Action | Attempt ID, logical operation ID, target identity, goal revision, authorization scope, dispatch state and evidence reference |
| Session | Current goal, suspended stack, queued goals, pause reason, provider choice and last confirmed checkpoint |

Persist changes atomically in a local store owned by the Windows user. Keep a durable record of intent before an external write. An interruption between dispatch and confirmation leaves the result **uncertain**. On recovery, inspect the destination before any retry. Do not store credentials or raw audio in these records.

## Interaction rules

| Input during work | Required transition |
|---|---|
| Speech begins | Yield playback. Hold pending desktop input until intent is clear. Preserve the goal and progress. |
| Status question | Read confirmed progress. Return to the previous state, including any pause or approval wait. |
| Addition or correction | Increment the revision only for a material change. Recheck affected work, invalidate obsolete actions and preserve other evidence. |
| “First do X” | Suspend the parent and start a child. Return to the last suspended goal when safe. A manual pause survives the child. |
| “Do X later” | Queue separately. Show the queue and allow removal before execution. |
| “Ruko”, “bas”, “pause” or standalone “stop” | Stop dispatch and pause. Only explicit resume releases the hold. |
| “Cancel this task” | Cancel the identified task. If the target is unclear, hold and ask. |
| “Cancel everything” | Cancel active, paused and queued goals and revoke outstanding approvals. |
| “Forget this report and start X” | End the superseded assignment and create a new goal ID. Never infer replacement from “now” alone. |
| Ambiguous fragment, mixed intent or conflicting directions | Apply clear restrictions immediately, hold affected actions and ask one specific question. |

### Goal states

| State | Exit condition |
|---|---|
| Draft | Sufficient scope and completion conditions are known, or a clarification is requested. |
| Queued | Selected for execution when the desktop is available, or cancelled. |
| Active | Next step requires input, a pause, a side task, verification, recovery or cancellation. |
| Waiting | Clarification, target selection, authorization or manual sign-in has been resolved. A status question cannot release this state. |
| Paused | Explicit resume and successful target revalidation, or cancellation. |
| Suspended | Child finishes and parent context is revalidated. Restore any prior hold. |
| Verifying | All required evidence matches the latest revision, or unresolved checks reopen. |
| Blocked | A named obstacle is resolved, the user explicitly changes scope, or the task is cancelled. |
| Completed or cancelled | Terminal. Further work requires a new goal. Retain evidence of previous actions. |

A global emergency stop takes precedence over every transition, releases held keys and buttons, silences playback and freezes all dispatch until the user explicitly resumes. It cannot undo a completed external action. A side task may start from an ordinary pause only on an explicit user request. No child can bypass an emergency stop.

## Functional requirements

### M1 · Goal continuity

| ID | Required behavior |
|---|---|
| FR-01 | Bhai shall accept typed and spoken goals and display the interpreted scope, intended output and completion conditions. It shall ask for missing information only when needed to choose a safe next action. |
| FR-02 | Bhai shall show active goal, current target, action, verified progress, blockers, microphone and screen-sharing state, provider, queue and accessible pause, resume and stop controls. |
| FR-03 | Bhai shall support English, Urdu, Roman Urdu and mixed instructions. Voice and text shall share intent handling. A transcript shall be visible and correctable. Spoken replies shall be optional and interruptible. |
| FR-04 | Bhai shall identify utterances by session, utterance and revision. It shall ignore duplicates and older revisions. Partial speech may prepare read-only work. Only a settled instruction may authorize a write. Stop and hold signals take effect immediately. |
| FR-05 | Bhai shall distinguish amendments, status, side tasks, queueing, replacement and cancellation using the interaction rules. A goal change shall invalidate pending actions based on old requirements before execution. |
| FR-06 | Bhai shall track coverage by input and requirement. A new column shall reopen missing checks for earlier rows while retaining valid values. Identical amendments shall have no additional effect. |
| FR-07 | Bhai shall answer progress questions from verified records without requesting desktop control. Separate reviewed, pending, missing and failed counts shall be available. |
| FR-08 | Bhai shall serialize desktop input, release held input on takeover, stop stale commands and recheck the active window, process, target and content after a focus or layout change. An ambiguous target shall block input. |
| FR-09 | Bhai shall preserve each suspended goal's position, requirements and evidence. Nested work shall return newest first. A failed child shall surface its blocker without falsely satisfying the parent. |
| FR-10 | Bhai shall checkpoint after each confirmed action and material goal change. On restart it shall offer recovery, identify uncertain writes and wait for explicit consent to resume. Cancelled goals shall stay cancelled. |
| FR-11 | Bhai shall observe the result of each action against an expected condition. After three unsuccessful attempts at the same step, it shall stop retrying, report attempts and request help. Uncertain writes shall never be retried automatically. |
| FR-12 | Bhai shall generate one Excel workbook from the approved fixture, reopen it and compare rows, fields and totals to the latest goal. It shall report the file path and exceptions. Missing source data shall remain visibly missing. |
| FR-13 | Bhai shall check local model availability and required capabilities before work. Support compatible Qwen and Llama configurations and optional Gemini. Local processing shall never switch to a cloud provider without explicit consent. |
| FR-14 | Bhai shall enforce authorization in the executor independently of model text. Require a decision for an external send, upload, submission, overwrite or deletion. Bind approval to the operation, revision, content and destination. Denial, changes or revocation shall invalidate pending permission. |
| FR-15 | Bhai shall distinguish trusted user input from web pages, documents, model output and captured speech echoes. Observed content cannot authorize actions, change the task or expand capture scope. |
| FR-16 | Bhai shall provide a local action history showing what changed, the supporting evidence and unresolved operations. It shall let the user clear history and explain the effect on recovery before removing an active checkpoint. |

### M2 · Cross-application workflows

| ID | Required behavior |
|---|---|
| FR-17 | Bhai shall operate Google and YouTube in a visible browser, track queries and inspected destinations, refine unsuccessful searches and report the title, URL and evidence for each match. For video results include channel identity. Apply FR-11 to repeated searches for the same evidence. |
| FR-18 | Bhai shall resolve a WhatsApp attachment by chat, sender, message context and file identity. When ambiguous it shall ask. It shall verify the local download and preserve its association with the source message. |
| FR-19 | Bhai shall inspect the requested Word sections and Excel sheets or ranges, write edits to a copy by default and reopen the result. It shall compare intended changes and unaffected content, including formulas. Unsupported, protected or inaccessible content shall be reported without destructive conversion. |
| FR-20 | Bhai shall present the course, assignment, destination and verified file before LMS upload. Upload and final submission require distinct approvals. If upload itself submits, disclose that effect and obtain submission approval before acting. |
| FR-21 | Bhai shall distinguish a selected file, uploaded draft and confirmed submission. It shall require matching portal evidence for success. After a timeout, inspect submission history and block further attempts if the outcome remains uncertain. |
| FR-22 | Bhai shall pause for login, verification challenges and account changes. The user handles credentials. After handback, verify the account and destination before continuing. |

## Interfaces and operating constraints

| Boundary | Contract |
|---|---|
| Windows and Office | Prefer accessible controls and structured file reads. For visual fallback, bind coordinates to the current frame, display scale and window. Reject stale frames. Do not infer full document coverage from a preview. |
| Speech and playback | Accept typed input when the microphone is unavailable. Provide push-to-talk or a clearly indicated listening session, mute and playback interruption. A speech failure must leave keyboard stop available. |
| Model adapter | Advertise supported text, image, audio and tool capabilities. Pass only the context required for the active step. Treat a proposed action as untrusted until checked by the executor. |
| Browser and accounts | Use the authorized visible session. Local inference still permits explicitly requested web navigation. A search sends the query to the selected website. Private file content requires separate authorization before disclosure. |
| Storage | Preserve originals by default. Use unique output names. If checkpoint storage fails, stop before the next write and report the failure. |

## Quality and privacy targets

These targets are proposed acceptance thresholds. Record hardware, model, language, connection and sample count with each measurement.

| ID | Acceptance measure |
|---|---|
| NFR-01 | In 30 trials with the model stalled, the local emergency control shall block new input within 250 ms at the 95th percentile. No queued action shall start after the stop is acknowledged. |
| NFR-02 | In 30 interruption trials, playback shall yield within 500 ms of detected user speech at the 95th percentile. Record transcript latency separately. |
| NFR-03 | For each supported language mode, test at least 10 additions, corrections, status queries and pause commands combined. Require zero unintended replacements or sensitive actions. Report clarification frequency separately. |
| NFR-04 | Inject failures before dispatch, after a write and before verification. Across all cases require zero duplicate writes, lost confirmed checkpoints or automatic restarts of cancelled goals. |
| NFR-05 | Local inference tests shall show no model traffic leaving the machine. Before cloud processing, disclose provider and transmitted data categories. Stop new transmission on withdrawal. Raw audio and images shall not be retained by default. |
| NFR-06 | All essential controls shall be keyboard accessible. Display microphone, capture, waiting and failure states in text as well as color. Verify controls at 100% and 150% Windows scaling. |

## Acceptance and traceability

The [shared test plan](../reviews/Test-Plan.md) defines T01 through T12. For a reproducible M1 fixture, use 12 UTF-8 text invoices and one output workbook. Invoice n has base price 100 × n and tax 10 × n. All dates except invoice 07 are known. Add tax and dates after invoice five. Verify 12 distinct rows, base total 7,800, tax 780 and combined total 8,580. Missing date 07 is an expected exception. An unreadable invoice is a blocker unless the user changes scope.

| Story | Requirements | Verification |
|---|---|---|
| US-01 | FR-01, FR-03 | Start by voice and text. Resolve two candidate folders without a new goal. |
| US-02 | FR-02, FR-08, NFR-06 | T02 and T03 with synthetic windows, then repeat with Office in M2. |
| US-03 | FR-05, FR-06, NFR-03 | T11 and invoice totals. Replay duplicate and out-of-order transcripts. |
| US-04 | FR-05, FR-06, FR-14 | Change planned output before export. Verify earlier evidence survives. |
| US-05 | FR-07 | T06 during a write and while paused. |
| US-06 | FR-03, FR-04, NFR-02 | T08 and T09 with simulated sends disabled. |
| US-07 | FR-08, FR-10, NFR-01 | Pause, resume, manual takeover and cancel with nested work. |
| US-08 | FR-09 | T10 with a simulated lookup in M1 and visible browser in M2. |
| US-09 | FR-10, FR-11, NFR-04 | T01, T07 and T12 with a crash during a save. |
| US-10 | FR-12, FR-16 | Reopen and compare the workbook. Repeat with a corrupted input. |
| US-11 | FR-13, FR-16, NFR-05 | Disable the local endpoint, decline Gemini and inspect outbound traffic. |
| US-12 | FR-17 | Misleading result, correct second result, then an unsuccessful search. |
| US-13 | FR-18 | T04 with duplicate filenames in a mock chat. |
| US-14 | FR-19 | T02 plus before-and-after comparisons of Word text and Excel formulas. |
| US-15 | FR-14, FR-20, FR-21 | T05 including revoked approval, changed file and lost receipt. |
| US-16 | FR-15, FR-22 | Embed conflicting directions in an attachment. Switch accounts during sign-in. |

**Release gate.** Pass every applicable case for the milestone using synthetic data and a mock portal before live trials. Record pass, fail or untested with evidence. Any lost goal, wrong-target edit, fabricated result, unapproved disclosure or duplicate write blocks release. No implementation or live acceptance results are claimed here.

## Decisions for review before implementation

1. Confirm the proposed meaning of “stop” as a recoverable pause and “cancel everything” as terminal.
2. Select the first Windows hardware and local model configuration for performance testing.
3. Identify the initial LMS and the exact evidence it provides after submission. Keep the mock portal until this is known.
4. Choose how long completed history should be retained. Until a policy is chosen, keep the recovery data local and minimize stored content.
