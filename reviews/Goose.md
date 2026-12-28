# Goose | Tool integration and task ownership

**Review basis** · Upstream documentation · [Source repository](https://github.com/aaif-goose/goose)

## What the project offers

Goose is a general-purpose agent with desktop and command-line interfaces, provider choices and extensions. It offers examples of connecting clients through ACP and exposing tools through MCP. These interfaces address different parts of an agent system.

## Where Bhai could go wrong

A Word editor, a browser and a voice assistant may all request desktop focus. If each tool owns the entire conversation, a status question can accidentally trigger another operation or interrupt an edit.

## Proposed Rust design for Bhai

Keep one Rust coordinator in charge of the goal and desktop input. Give each adapter a narrow operation such as read cells, create report copy or inspect receipt. Return structured results with an action ID and target. Restrict available tools by task.

## Acceptance test

While a document adapter is writing a test copy, request status and a browser lookup. Status should require no desktop input. The browser should wait until the document action reaches a safe point.

## Further reading

[Goose documentation](https://goose-docs.ai/)

[All reviews](README.md) · [Shared test plan](Test-Plan.md)
