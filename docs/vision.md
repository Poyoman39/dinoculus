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

- The window opens only once the load command has finished (`src/main.rs:111`).
- Highlighting runs file by file in diff order, not the visible file first, and restarts from scratch on every refresh that changes the diff (`src/review.rs:825`, `src/review.rs:731`).
- The side panel renders every card, it is not virtualized (`src/panel.rs:76`).

Measure before optimizing: `DINOCULUS_TRACE` records frame timings (`src/trace.rs:62`).

### Clarity

Confirmed in use:

- The comment box is a single line: Enter saves, no new line, no undo, no word moves (`src/input.rs:54`), although comments render markdown.
- No keyboard navigation in the diff: only `cmd-f`, `cmd-g` and `cmd-q` are bound (`src/search_bar.rs:36`, `src/main.rs:186`).
- Nothing shows while a review loads, because no window exists yet (`src/main.rs:111`).
- A comment targets one line, never a range (`src/review.rs:63`).
- Inline threads are clamped to two lines and can only be answered from the panel (`src/rows.rs:436`, `src/rows.rs:456`).
- The viewed state of files is lost at every launch (`src/review.rs:188`).
- Changed lines are colored as a whole, without the changed words.
- Lines around a hunk cannot be expanded, although the full file is often provided through `sources`.
- No way to open a line in the editor.

## Priorities

| # | Improvement | Principle | Impact | Cost |
| --- | --- | --- | --- | --- |
| 1 | Multi-line comment box: new line, word moves, undo | Clarity | High | Low to medium |
| 2 | Keyboard navigation: next and previous file or hunk, comment the current line, toggle viewed, submit | Speed | High | Medium |
| 3 | Open the window at once with a loading state, load in the background | Speed, Clarity | High | Low to medium |
| 4 | Open the current line in the editor | Editor boundary | Medium | Low |
| 5 | Keep the viewed state per review across launches | Clarity | Medium | Medium |
| 6 | Full threads inline, reply in place | Clarity | Medium | Medium |
| 7 | Highlight the changed words in changed lines | Clarity | Medium | Medium |
| 8 | Expand context around hunks from `sources` | Clarity | Medium | Medium |
| 9 | Comment on a line range | Clarity | Medium | High: the submit contract gains a start line |

On hold until a large change feels slow, measured with `DINOCULUS_TRACE`: highlight the visible file first and keep unchanged highlights on refresh; virtualize the side panel.

[Back to the README](../README.md)
