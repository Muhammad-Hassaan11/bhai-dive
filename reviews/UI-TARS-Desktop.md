# UI-TARS Desktop | Visual interaction and target selection

**Review basis** · Upstream documentation · [Source repository](https://github.com/bytedance/UI-TARS-desktop)

## What the project offers

UI-TARS Desktop connects a visual model to computer and browser operators. The repository demonstrates local and remote operation. Its examples include changing an editor setting and inspecting a web page. The useful design question is how a proposed action maps back to what the user sees.

## Where Bhai could go wrong

An icon without an accessible name may require vision. A predicted position belongs to one specific frame. Scrolling, scaling or a popup can invalidate that position before the pointer arrives.

## Proposed Rust design for Bhai

Attach a frame ID, window bounds and display scale to each visual action. Reject coordinates when the window moves. For ambiguous icons, highlight the candidate and request clarification. After clicking, verify the expected panel or value.

## Acceptance test

Ask for the filter icon in a mock spreadsheet. Resize the window between planning and execution and introduce a second similar icon. Verify that the stale click is discarded and the correct filter panel opens.

## Further reading

[Desktop operators and demos](https://github.com/bytedance/UI-TARS-desktop#readme)

[All reviews](README.md) · [Shared test plan](Test-Plan.md)
