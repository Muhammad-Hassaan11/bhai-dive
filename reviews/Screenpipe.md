# Screenpipe | Finding earlier work without losing context

**Review basis** · Upstream documentation · [Source repository](https://github.com/screenpipe/screenpipe)

## What the project offers

Screenpipe describes event-driven capture around desktop activity, a local searchable SQLite index and an API for retrieving screen, audio and frame information. This offers a way to recover context when a user refers to an earlier window.

## Where Bhai could go wrong

A matching search result tells Bhai where something was seen. It cannot prove that a file was saved or identify which of two similarly named documents the user intended. Captured screen and voice data can also contain unrelated private information.

## Proposed Rust design for Bhai

Start with task-scoped records such as document ID, page, completed checks and timestamp. Make additional capture optional. Keep retention short and allow deletion. Reopen the original source to verify any fact retrieved from history.

## Acceptance test

Review two files with the same name in different folders. Ask to return to the first one. Confirm the correct folder and page, then delete the task history and verify it no longer appears in search.

## Further reading

[Capture and local storage design](https://github.com/screenpipe/screenpipe#readme)

[All reviews](README.md) · [Shared test plan](Test-Plan.md)
