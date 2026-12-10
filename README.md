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

<p align="center"><a href="assets/dinoculus.mp4"><img src="assets/dinoculus.webp" width="100%" alt="dinoculus in agent mode: a click in the file tree jumps to src/review.rs, a click on a line opens the comment editor, a question badge and a comment are saved as a card in the side panel, a praise comment is added on src/rows.rs, then Send feedback sends both comments and the footer shows Sent to the agent"></a></p>

dinoculus is a pure viewer, built with [GPUI](https://gpui.rs), the UI framework of Zed: it shows a diff in a GitHub-style view (dark or light, following macOS) and collects review comments. It knows nothing of GitHub or rexomp. An adapter gives it two shell commands: one that loads the review, one that receives the comments (see [Adapter contract](docs/adapter-contract.md)). [rexomp](https://github.com/Poyoman39/rexomp) is that adapter. Run with no arguments inside a git repository, it shows the uncommitted changes. Without `--submit` (or with `--stdout`), Send feedback prints the comments as JSON on stdout and quits:

```sh
feedback=$(dinoculus)      # uncommitted changes of the current repository
git diff | dinoculus       # a diff on stdin
dinoculus review.json      # a load JSON or a diff file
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

## Quick start

1. Install dinoculus (see above).
2. Open a review through rexomp: `rexomp review [slug | worktree path | https://github.com/<owner>/<repo>/pull/<n>]`.
3. Click the + next to a line number (or drag in the line-number margin) to comment: Enter adds a line, Cmd+Enter saves, Esc cancels.
4. Press the submit button to send your drafts.

All the details: [Usage](docs/usage.md).

## What it does

- **Agent or GitHub mode.** A rexompTab or worktree sends comments as one prompt to its agent; a pull request URL turns them into one GitHub review. → [Modes](docs/usage.md#modes)

- **A file tree of the changed files.** Click one to jump to it, or hide the tree. → [File tree](docs/usage.md#file-tree)

- **Syntax highlighting and image previews.** Changed files are highlighted in the background; images get a Before/After preview. → [Highlighting and previews](docs/usage.md#syntax-highlighting-and-image-previews)

- **Line comments as drafts.** Click the + next to a line number, or drag in the line-number margin over a range of lines, to comment; drafts stay in memory until you submit them. → [Commenting](docs/usage.md#commenting)

- **Conventional comment badges.** Pick a label and decoration; badges show as colored pills. → [Badges](docs/usage.md#conventional-comment-badges)

- **Review threads and replies.** Threads show under their lines and in the side panel; draft replies go out with your comments. → [Threads](docs/usage.md#threads-and-replies)

- **Refresh keeps your drafts.** Drafts stay on their lines; one whose line left the diff is dropped with a notice. → [Refresh](docs/usage.md#refresh)

- **Plug any adapter.** Two shell commands, one to load the review, one to receive the comments. → [Adapter contract](docs/adapter-contract.md)

## Credits

The comment text input is adapted from GPUI's `examples/input.rs` (Zed Industries, Apache-2.0).

## License

LGPL-3.0-only, like rexomp. See [COPYING.LESSER](COPYING.LESSER) and [COPYING](COPYING).
