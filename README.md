# Bhai 0.3 | Windows desktop agent

Bhai keeps the current assignment, additional requirements and checked work together. The new console is written in Rust. Its built-in task reviews structured text invoices and creates a verified Excel workbook. General goals are tracked manually with optional local AI advice. Live mode controls the desktop. The older DeskDive launcher remains as a separate legacy mode.

## Live mode

Run `.\install.ps1` once. It builds Bhai and puts it on the Desktop and in the Start menu. Then double-click Bhai, type a goal and watch it work with your real mouse and keyboard. `bhai live "your goal"` does the same from a terminal.

1. Open Settings, choose a model and paste its key. Keys go to Windows Credential Manager, or set `GEMINI_API_KEY`, `XAI_API_KEY` or `GROQ_API_KEY`.
2. Allow that company to receive screenshots. Local models need no permission because nothing leaves the computer.
3. Type a goal and press Start.

| Model | Runs | Notes |
|---|---|---|
| Gemini | Google | Also powers two-way voice |
| Groq | Groq | Hosts open models such as Qwen. Different from Grok |
| Grok | xAI | |
| Local | Ollama on this computer | `ollama pull qwen3-vl:4b` |
| Claude Code | Anthropic | Uses the signed-in `claude` program |

| You do | Bhai does |
|---|---|
| Type while it works and press Steer | Adds the instruction to the same goal |
| Move the mouse | Holds back, then looks again |
| Click or type in another window | Stops until you steer or press Resume |
| Press Esc twice, or say ruko | Stops at once |
| Ask what a paragraph says | Writes the answer beside it. It closes when the screen changes |
| `save recipe weekly`, later `run recipe weekly` | Repeats a finished goal, using the old steps as guidance |

Code enforces these limits, whatever the model says ([gate.rs](live/gate.rs)).

- Sending, submitting, deleting, buying, installing, command shells and money pages wait for Allow once. The approval covers that one action on that one target.
- It never types into password fields, blacks them out in screenshots and hides card numbers in text it reads. A card number visible elsewhere in the picture is not hidden.
- Settings can block apps and sites, cap daily steps, require plan approval, switch the mouse or keyboard off and set pointer speed.
- `%LOCALAPPDATA%\Bhai\actions.jsonl` records each action and its result. Typed text is recorded only as a character count.

The risk check reads button names and window titles. An unlabeled icon or an unfamiliar language can get past it, so supervise important work.

## Project documentation

| Document | What it covers |
|---|---|
| [Software requirements specification (SRS)](specs/02-srs.md) | Functional requirements, privacy targets, milestones and acceptance criteria |
| [User stories](specs/01-user-stories.md) | 16 scenarios for changing, pausing and resuming work |
| [Research overview](RESEARCH.md) | Design comparisons and lessons for Bhai |
| [11 project reviews](reviews/README.md) | Source reviews and documentation studies of desktop and voice agents |
| [Acceptance test plan](reviews/Test-Plan.md) | The 12-invoice exercise and interruption tests |

The SRS and user stories describe planned behavior. Live mode and the demo below show what works today.

## Try the offline demo

From a fresh checkout with stable Rust and Cargo installed, run the following in PowerShell.

```powershell
cargo run --locked -- demo
```

Each run creates a fresh folder inside %LOCALAPPDATA%\Bhai\demos. The demo generates 12 synthetic invoices, reviews five, adds tax and dates, asks for status, pauses, records a simulated side task and reopens the checkpoint. It then finishes the report and verifies the saved workbook. Expect base 7,800, tax 780, total 8,580 and one missing date on invoice 07. No network, model, Office installation or reference clone is required.

## Track a goal

Run `cargo run --locked -- agent` and enter one line at a time.

```text
goal Compare three suppliers and prepare one spreadsheet
note Supplier A quoted 150 per box
also include delivery dates
kitna kaam hua?
ruko
first Check the spelling of supplier B
done Confirmed the spelling on the invoice
resume
later Review next month's budget
status
exit
```

The first task remains paused when you finish the side task. A side task's result becomes a note on its parent. On the next launch, review the recovered task and type `resume`. Use `done <evidence>` for a manually completed task. The next queued task appears after the current one finishes. Use `cancel` for the current task, `cancel all` for the entire stack and queue, and `history` for outcomes.

The console accepts a small vocabulary of typed English, Roman Urdu and Urdu phrases. It supports `pause`, `stop`, `ruko`, `bas`, `رکو` and `emergency stop`. The latter holds the whole session. Controls take effect between operations. They cannot undo a save already in progress. Unknown commands leave the goal unchanged. Use `add <detail>` for arbitrary manual requirements.

## Review real text invoices

Use a dedicated folder containing up to 1,000 regular UTF-8 .txt files of at most 64 KiB each, one invoice per file. Files in subdirectories are ignored. File names identify invoices. Example input

```text
Price: 100.00
Tax: 10
Date: 2026-01-01
```

Price is required. Tax is required when requested. Dates use YYYY-MM-DD. Omit the date line when unknown. Amounts are nonnegative decimals with up to two fractional digits and no currency signs or grouping separators. Unsupported fields, invalid dates and duplicate keys stop review. Word, PDF, scans and existing Excel files are outside this reader's scope.

In the console, replace the example directory with your own.

```text
report C:\Invoices
step
add tax and dates
run
```

You can ask for status or change fields during a run. Wait for “ready to save” and type `save`. Bhai checks the selected fields against the source files, creates a new workbook, reopens it with an independent reader and compares the cells. It will not overwrite an existing workbook. The output path appears in the console and history.

- Use `run` after correcting a malformed input. Use `recheck` then `run` when a checked value changes. Start a new report if the file list changes.
- Use `resume` then `reconcile` after an interrupted save. A matching workbook completes the task. If no output exists, explicitly request another save. A differing file is left alone.
- To try the invoice commands without personal data, use the demo's invoices folder in a fresh workspace.

## Optional local advice

For manual goals, `plan` sends only the current goal description, requirements and notes to an Ollama-compatible server on 127.0.0.1 port 11434. It returns a suggestion and never dispatches model output. Network proxies and redirects are disabled. There is no automatic cloud fallback. Use a trusted locally hosted model. The server controls how it processes the prompt.

The default is qwen3:4b. To select another installed model before launching, set `$env:BHAI_MODEL = "llama3.2"`. Bhai does not download models. If you change or pause the task, the eventual response is discarded. An already submitted request may continue on the server until it finishes or times out.

## Storage and privacy

The console stores plaintext session.json, a lock file and verified workbooks under %LOCALAPPDATA%\Bhai. Set BHAI_HOME to choose a private directory. Use one console per workspace. The checkpoint contains active goals, notes, source paths, selected invoice values and outcome history. Avoid secrets. `clear history` removes finished summaries only. It preserves current work, workbooks and separate demo folders. If a checkpoint is unreadable, Bhai stops without replacing it. Back up the directory before attempting recovery.

## Earlier desktop launcher

`preview` prints a prompt. `local` launches the installed DeskDive executable with local.toml. `voice` requires the installed personal build, voice.toml and Gemini credentials. Gemini can receive audio, prompts and screenshots. The temporary voice profile contains the goal and is removed on normal exit. Forced termination may leave the profile behind.

These modes use separate sessions and have no access to the new console's live task manager. They still rely on model instructions for approvals. Do not use them for sensitive sends or submissions. Press Escape twice to leave a desktop session. They expect their configuration at the build location.

## Build and test

Use a Rust toolchain with Cargo supporting edition 2021 and Rust 1.89 or newer. The local Windows toolchain used here is Rust 1.101.0 GNU. From the bhai directory with the project-local toolchain installed

```powershell
$env:RUSTUP_HOME = "$PWD\.rustup"
$env:CARGO_HOME = "$PWD\.cargo-home"
$env:Path = "$PWD\.rustup\toolchains\stable-x86_64-pc-windows-gnu\bin;$env:Path"
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo build --release --locked
.\target\release\bhai.exe demo
```

[Regression tests](agent/tests.rs)
