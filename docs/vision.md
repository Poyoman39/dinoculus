# Vision

[Back to the README](../README.md)

## Guiding principles

Every feature and fix is weighed against two principles:

1. **Speed.** Opening, scrolling, navigating and commenting on a review feel instant, even on large changes.
2. **Clarity.** Every screen reads at a glance; the developer always knows where they are, what is pending and where comments go.

## Three uses

| Use | How it opens | Where the feedback goes |
| --- | --- | --- |
| Review an agent's work | `rexomp review <slug>` (agent mode) | One prompt to the agent |
| Review a colleague's pull request | `rexomp review <pr url>` (GitHub mode) | One GitHub review |
| Review your own work | `dinoculus` with no arguments, or a diff on stdin | Printed on stdout; the caller decides what to do with it |

dinoculus never decides what happens to the feedback: the adapter or the calling script does.

## What dinoculus brings compared to a code editor

A code editor such as Zed already shows diffs, has a git panel and an LSP. dinoculus is not an editor: it is a reviewer's window.

| dinoculus does | dinoculus leaves to the editor |
| --- | --- |
| The whole change at once, file by file, with a viewed state per file | Editing code |
| Draft comments collected, then sent together as one review or one prompt | Go to definition, references, LSP diagnostics |
| Pull request threads in place, with draft replies | Blame and history |
| Conventional comment badges | Staging, committing, branching |
| Any source through an adapter: an agent, GitHub, a plain diff | Accepting or rejecting an agent's edits hunk by hunk |

When the reviewer needs the editor, dinoculus hands over the line instead of copying the feature.

## Audit

### Speed

Nothing feels slow in daily use today. Risks to watch on large changes:

- Highlighting runs file by file in diff order, not the visible file first, and restarts from scratch on every refresh that changes the diff.
- The side panel renders every card, it is not virtualized.

Measure before optimizing: `DINOCULUS_TRACE` records frame timings. On hold until a large change feels slow: highlight the visible file first and keep unchanged highlights on refresh; virtualize the side panel.

[Back to the README](../README.md)
