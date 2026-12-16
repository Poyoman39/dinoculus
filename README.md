<p align="center">
  <img src="assets/icon.png" alt="dinoculus" width="128">
</p>

<p align="center">
  <b>A small native code review window: a GitHub-style diff and your review comments, nothing more.</b>
</p>

<p align="center">
  <a href="https://github.com/Poyoman39/dinoculus/releases/latest"><img src="https://img.shields.io/github/v/release/Poyoman39/dinoculus" alt="Latest release"></a>
  <a href="COPYING.LESSER"><img src="https://img.shields.io/badge/license-LGPL--3.0-blue" alt="License: LGPL v3"></a>
</p>

<p align="center"><a href="assets/dinoculus.mp4"><img src="assets/dinoculus.webp" width="100%" alt="dinoculus in agent mode: a click in the file tree jumps to src/review.rs, the + next to a line number opens the comment editor, a question badge and a comment are saved as a card in the side panel, a praise comment is added on src/rows.rs, then the submit button sends both comments"></a></p>

dinoculus is a pure viewer, built with [GPUI](https://gpui.rs), the UI framework of Zed: it shows a diff in a GitHub-style view (dark or light, following macOS) and collects review comments. It knows nothing of GitHub or rexomp. An adapter gives it two shell commands: one that loads the review, one that receives the comments (see [Adapter contract](docs/adapter-contract.md)). [rexomp](https://github.com/Poyoman39/rexomp) is that adapter. Run with no arguments inside a git repository, it shows the uncommitted changes. Without `--submit`, the "Print to stdout" button prints the comments as JSON on stdout and quits:

```sh
feedback=$(dinoculus)      # uncommitted changes of the current repository
git diff | dinoculus       # a diff on stdin
dinoculus review.json      # a load JSON or a diff file
dinoculus src              # every file of a folder, no diff
```

## Install

With the installer (installs into `~/.cargo/bin` and updates itself):

```sh
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/Poyoman39/dinoculus/releases/latest/download/dinoculus-installer.sh | sh
```

With Homebrew (prebuilt binaries, updated with `brew upgrade poyoman39/tap/dinoculus`):

```sh
brew install poyoman39/tap/dinoculus
```

From git (does not update itself):

```sh
cargo install --git https://github.com/Poyoman39/dinoculus --locked
```

Building from a clone: [Development](docs/development.md).

## What it looks like

![Agent mode: file tree, highlighted diff and feedback panel](assets/screenshots/agent-mode.png)
*Agent mode: the changed files on the left, the diff in the middle, your feedback for the agent on the right.*

![GitHub mode: a pull request with review threads and conventional comment badges](assets/screenshots/github-mode.png)
*GitHub mode: review threads under their lines and in the panel, conventional comment badges as colored pills, Comment or Request changes on submit.*

## Attention heat map

Per-hunk scores draw your eye to the code that deserves it: a neutral grey band in the diff margin, marks on the diff scrollbar, and a band on each file in the file tree (the file's highest level). Scores from 0.4 to 0.7 show faint, 0.7 and up stronger, below 0.4 nothing; hovering a band shows its level and score. A line that must not ship as is (leaked secret, debug output left in, destructive change, obvious bug) gets an amber hatched band instead, and hovering it shows why. It only highlights, never hides: you still judge every line.

Scores come from the load JSON (`attention` field, see [Adapter contract](docs/adapter-contract.md)) or from any local LLM or agent CLI that dinoculus runs itself (for example `omp -p` or `claude -p`): on demand with `a` or the Attention pill in the title strip, or automatically after each load. The command reads the hunks and the expected format on stdin.

Once scores exist, `o`, the Attention pill's menu or the sort button at the top of the file tree sorts the files by attention: a flat list with flagged files first, then the highest scores, and the diff in the same order. With `auto_sort = true`, this happens on its own as soon as scores arrive.

Set it up in the Settings modal (Cmd+,) or a config file:

```toml
[attention]
command = 'claude -p --no-session-persistence --tools "" --strict-mcp-config --disable-slash-commands --effort low'
auto = true
auto_sort = true
```

With no attention command configured, dinoculus uses omp's or Claude Code's lean command when found on PATH.

→ [Settings](docs/usage.md#settings), details in [Usage](docs/usage.md).

## Quick start

1. Install dinoculus (see above).
2. Open a review through rexomp: `rexomp review [slug | worktree path | https://github.com/<owner>/<repo>/pull/<n>]`.
3. Click the + next to a line number (or drag in the line-number margin) to comment: Enter adds a line, Cmd+Enter saves, Esc cancels.
4. Press the submit button to send your drafts.

All the details: [Usage](docs/usage.md).

## What it does

- **Attention heat map.** Per-hunk scores, from the load or a local LLM CLI, mark the hunks that deserve a close look. → [Attention heat map](#attention-heat-map)

- **Agent or GitHub mode.** A rexompTab or worktree sends comments as one prompt to its agent; a pull request URL turns them into one GitHub review. → [Modes](docs/usage.md#modes)

- **A file tree of the changed files.** Click one to jump to it, or hide the tree. The current file's header stays at the top of the diff; click a file header to collapse or expand it. → [File tree](docs/usage.md#file-tree)

- **Syntax highlighting and image previews.** Changed files are highlighted in the background; images get a Before/After preview. → [Highlighting and previews](docs/usage.md#syntax-highlighting-and-image-previews)

- **Line comments as drafts.** Click the + next to a line number, or drag in the line-number margin over a range of lines, to comment; drafts are kept until you submit them, and restored when you relaunch the same review. Suggest change (Cmd+G) proposes a replacement of the lines, GitHub style, shown as a diff. → [Commenting](docs/usage.md#commenting)

- **Text selection and search.** Drag over code or double-click a word to select, Cmd+C copies; Cmd+F searches (the selection, if any) and Cmd+click searches the word under the mouse, with matches marked on the diff scrollbar and matching rows highlighted. Right-click a line to open it in your editor, comment it or search the word under the mouse. → [Commenting](docs/usage.md#commenting)

- **Code dimming.** `d` (or the switch) cycles Off / Commented files only (default) / All files, dimming code so comments stand out; a file counts as commented when it has a draft comment or an open thread on one of its lines. Hovering a file's code shows it at full brightness.

- **Conventional comment badges.** Pick a label and decoration; badges show as colored pills. → [Badges](docs/usage.md#conventional-comment-badges)

- **Review threads and replies.** Threads show under their lines and in the side panel, replies as sub-cards; resolved threads fold to a one-line summary, threads outside the diff are listed under their file header, and every comment has a mark on the diff scrollbar. A thread's Submit button saves your reply as a draft, Resolve marks the thread, applied when you submit. → [Threads](docs/usage.md#threads-and-replies)

- **Refresh keeps your drafts.** Drafts stay on their lines; one whose line left the diff is dropped with a notice. → [Refresh](docs/usage.md#refresh)

- **Submit names its destination.** The submit button names its destination (e.g. "Send to GitHub"), or "Print to stdout" without `--submit`; with both `--submit` and `--stdout` the submit modal lets you pick stdout, the submit command, or both; after a successful submit dinoculus quits, a failed one keeps the window open with the error. → [Adapter contract](docs/adapter-contract.md)

- **Settings without restart.** Cmd+, (or dinoculus > Settings…, or the Settings pill) edits the editor command, attention command and auto-run, saved to your user config. → [Settings](docs/usage.md#settings)

- **Plug any adapter.** Two shell commands, one to load the review, one to receive the comments. → [Adapter contract](docs/adapter-contract.md)

## License

LGPL-3.0-only, like rexomp. See [COPYING.LESSER](COPYING.LESSER) and [COPYING](COPYING).
