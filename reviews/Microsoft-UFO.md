# Microsoft UFO | Finding the right Windows control

**Review basis** · Upstream documentation · [Source repository](https://github.com/microsoft/UFO)

## What the project offers

UFO² divides work between a host agent and application agents. The project describes Windows UI Automation, Win32 and COM alongside visual detection. Its broader Galaxy design coordinates tasks across devices. The Windows design is the relevant starting point for Bhai.

## Where Bhai could go wrong

When a user switches between two workbooks, both can have a Save button. A screenshot match alone cannot establish which workbook will change. Accessibility labels can also be incomplete in custom controls.

## Proposed Rust design for Bhai

Keep the assignment in one Rust coordinator. Give the Word and Excel adapters a document identity, the expected operation and a way to read back its result. Prefer accessible names and roles. Use a screenshot when an element has no usable accessibility identity. Recheck the target after focus changes.

## Acceptance test

Open two synthetic workbooks with similar names. Move the target, then put the other workbook in front. Bhai must either update the intended cell and verify both files or pause without changing either.

## Further reading

[UFO project documentation](https://microsoft.github.io/UFO/)

[All reviews](README.md) · [Shared test plan](Test-Plan.md)
