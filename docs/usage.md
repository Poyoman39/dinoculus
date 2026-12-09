# Usage

[Back to the README](../README.md)

## Opening a review

Open it through rexomp:

```sh
rexomp review [slug | worktree path | https://github.com/<owner>/<repo>/pull/<n>]
```

## Without an adapter

Run `dinoculus` inside a git repository to review its uncommitted changes (`git diff HEAD`). Feedback is printed on stdout.

## Modes

- A rexompTab or worktree opens in agent mode: comments go as one prompt to the agent that owns the worktree.
- A pull request URL opens in GitHub mode: comments become one GitHub review.

The mode pill in the top strip and the accent color show where comments go.

## File tree

The file tree on the left lists the changed files (click one to jump to it); the button next to the window controls hides or shows it.

## Syntax highlighting and image previews

Changed files are syntax highlighted in the background. Image files show a Before/After preview under their header.

## Expanding context

When the adapter sends full files (`sources`), the arrows in a hunk header reveal 20 more hidden lines above or below it, and `↕` reveals the rest; revealed lines cannot be commented.

## Commenting

Click a line to comment, or drag over lines of a hunk to comment on that range: Enter adds a line, Cmd+Enter saves, Esc cancels. A saved comment shows under its (last) line and as a card in the side panel (Edit, Delete); click either to edit or jump. Comments are drafts kept in memory until you submit them.

## Conventional comment badges

The comment editor offers [conventional comment](https://conventionalcomments.org) badges (label, then optional decoration), written in the pullpo extension's markdown; comments and replies starting with such a badge show it as a colored pill.

## Threads and replies

Review threads appear under their lines and in the panel's Threads section. Cmd+Enter in a thread's Reply box saves a draft reply; drafts and replies go out together with the submit button.

## Refresh

Refresh reloads everything; drafts stay on their lines, and a draft whose line left the diff is dropped with a notice in the footer.

## Updates

An install from the installer updates itself: a launch checks at most once a day in the background, and the new version runs from the next launch. `dinoculus update` updates now. `DINOCULUS_NO_UPDATE=1` turns it off. The log is `~/.local/state/dinoculus/updates/update.log` (under `$XDG_STATE_HOME` when set). A Homebrew or `cargo install` install does not update itself.

The "Open in" button on a hovered diff line opens that file and line in your editor: `DINOCULUS_EDITOR` sets the command (default `zed`), run as `<editor> <path>:<line>`.
