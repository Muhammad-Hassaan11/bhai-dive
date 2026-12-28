# Agent S | Recovering a multi-step workflow

**Review basis** · Upstream documentation · [Source repository](https://github.com/simular-ai/Agent-S)

## What the project offers

The Agent S repository contains several generations of computer-use research. Agent S2 explores cooperation between general and specialist components. The repository separately identifies Agent S3 as the implementation in gui-agents. Their designs should be evaluated independently.

## Where Bhai could go wrong

Consider a request to retrieve a document, analyze it and prepare a submission. A download can open in a viewer instead of the expected folder. Restarting the entire plan can create duplicate downloads or lose the selected chat.

## Proposed Rust design for Bhai

Represent each step by an outcome and evidence. A retrieval step returns a local file identity and its source. The analysis step reads that exact file. If the viewer opens unexpectedly, locate and verify the file before deciding which step to retry.

## Acceptance test

Use a mock chat with two attachments named Report.pdf. Open the selected download in a viewer, then interrupt. Check that the report cites the intended attachment and only one copy is downloaded.

## Further reading

[Research and implementation versions](https://github.com/simular-ai/Agent-S#readme)

[All reviews](README.md) · [Shared test plan](Test-Plan.md)
