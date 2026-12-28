# Browser Use | Visible browser research and downloads

**Review basis** · Upstream documentation · [Source repository](https://github.com/browser-use/browser-use)

## What the project offers

Browser Use offers browser automation, local browser connections, profile selection and custom tools. These features make it relevant to searches that cross several tabs or require an existing signed-in session.

## Where Bhai could go wrong

The first search result may be irrelevant. A completed click may only open a preview. An LMS page can show a selected filename even though no submission exists. Each of these states needs a different next action.

## Proposed Rust design for Bhai

Record the current query, page title, URL and missing evidence. Refine the query when results fail the goal. Keep a visible browser and bind downloads to the initiating page. Separate file selection, upload completion and submission receipt into three distinct states.

## Acceptance test

Use a test portal with a misleading first result and a slow download. After a simulated connection loss, check submission history before any retry. Pass only when the file, course and receipt agree.

## Further reading

[Browser Use documentation](https://docs.browser-use.com/)

[All reviews](README.md) · [Shared test plan](Test-Plan.md)
