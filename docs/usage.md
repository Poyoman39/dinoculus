# Usage

[Back to the README](../README.md)

## Opening a review

Open it through rexomp:

```sh
rexomp review [slug | worktree path | https://github.com/<owner>/<repo>/pull/<n>]
```

## Without an adapter

Run `dinoculus` inside a git repository to review its uncommitted changes (`git diff HEAD`). Feedback is printed on stdout.

Run `dinoculus <dir>` to review the files of a folder whole, with no diff (files ignored by git and binary files are skipped).

## Modes

- A rexompTab or worktree opens in agent mode: comments go as one prompt to the agent that owns the worktree.
- A pull request URL opens in GitHub mode: comments become one GitHub review.

The mode pill in the top strip and the accent color show where comments go. A long branch name in the pill is shortened in the middle, more so in a narrow window; hover the pill to see it whole.

## File tree

The file tree on the left lists the changed files (click one to jump to it); the button next to the window controls hides or shows it.

## Syntax highlighting and image previews

Changed files are syntax highlighted in the background. Image files show a Before/After preview under their header.

## Expanding context

When the adapter sends full files (`sources`), the arrows in a hunk header reveal 20 more hidden lines above or below it, and `↕` reveals the rest; revealed lines cannot be commented.

## Commenting

Click the + next to a line number to comment, or drag in the line-number margin over lines of a hunk to comment on that range: Enter adds a line, Cmd+Enter saves, Esc cancels. Suggest change (Cmd+G in the editor) inserts a ```` ```suggestion ```` block holding the commented lines, to edit into the change you propose (not offered when the range has removed lines); comments and threads show such a block as a diff against those lines. A saved comment shows under its (last) line and as a card in the side panel (Edit, Delete); click either to edit or jump. Comments are drafts kept until you submit them; they are restored when you relaunch the same review. Clicking code moves the line cursor there; the cursor's line is also marked on the diff scrollbar. Dragging over code selects text, double-clicking selects a word: Cmd+C copies it, Cmd+F searches it. Holding Cmd underlines the word under the mouse; Cmd+clicking it opens the search with that word.

Right-clicking a diff line opens a menu: "Open in <editor>" opens that file and line in your editor, run as `<editor command> <path>:<line>`; "Comment line" comments it; "Find word" searches the word under the mouse (right-clicking code selects it). On macOS it is the system menu.

## Keyboard shortcuts

Outside a text box:

- `j` / `↓`, `k` / `↑`: next, previous line
- `n`, `Shift+N`: next, previous hunk
- `]`, `[`: next, previous file
- `c` or Enter: comment the selected line
- `v`: toggle the file's viewed state
- `d`: cycle dimming (Off, Commented files only, All files)
- `a`: run the attention command
- `o`: sort the files by attention, or back to the default order
- Cmd+Enter: open the submit modal
- Cmd+C: copy the selected text
- Cmd+,: open the settings
- Esc: close the settings

Anywhere:

- Cmd+F: search; Cmd+click a word: search it; Cmd+G or Shift+Enter, Shift+Cmd+G: next, previous match
- Cmd+G in the comment editor: insert a suggested change
- Alt+Cmd+C, Alt+Cmd+W, Alt+Cmd+X: toggle case sensitive, whole word, regex
- Cmd+Q: quit

## Conventional comment badges

The comment editor offers [conventional comment](https://conventionalcomments.org) badges (label, then optional decoration), written in the pullpo extension's markdown; comments and replies starting with such a badge show it as a colored pill.

## Threads and replies

Review threads appear under their lines and in the panel's Threads section. A resolved thread shows as a one-line summary under its line; click it to expand the thread. Threads whose line is no longer in the diff are counted in a line under the file header ("2 comments outside the diff"); click it to show them there. Every draft comment and thread also has a mark on the diff scrollbar. Cmd+Enter in a thread's Reply box, or its Submit button, saves a draft reply; Resolve marks the thread, resolved when you submit; drafts and replies go out together with the submit button.

## Refresh

Refresh reloads everything; drafts stay on their lines, and a draft whose line left the diff is dropped with a notice in the footer.

## Updates

An install from the installer updates itself: a launch checks at most once a day in the background, and the new version runs from the next launch. `dinoculus update` updates now. `DINOCULUS_NO_UPDATE=1` turns it off. The log is `~/.local/state/dinoculus/updates/update.log` (under `$XDG_STATE_HOME` when set). A Homebrew or `cargo install` install does not update itself.

An "Attention" pill in the title strip, or `a`, runs the attention command: it scores each hunk by how much a reviewer's attention it deserves. Its stdin holds the hunks and the expected format; its stdout is `{"attention": [{ "path": "src/a.rs", "hunk": 0, "score": 0.8 }]}` (same shape as the load `attention` field). It runs without a timeout; the pill shows a spinner and the elapsed seconds meanwhile. Scores below 0.4 show nothing, 0.4 to below 0.7 a faint grey band at the left of the hunk and a faint mark in the diff scrollbar, 0.7 and up a stronger one; each file in the tree shows its highest level as a band too. Hovering the band highlights it and shows its level and score. The command may also flag a line that must not ship as is (leaked secret, debug output left in, destructive change, obvious bug): that line gets an amber hatched band at its left and an amber mark in the diff scrollbar, its file gets an amber hatched band in the tree, and hovering the line shows the reason at its right end. Its result replaces the current scores; a failure shows the first stderr line in the footer. A load or refresh resets the scores to the load ones. Without an attention command there is no pill.

Once scores exist, the pill reads "Attention map" and opens a menu: Re-run analysis, and Sort by attention. The sort button at the top of the file tree offers Default order or Attention (Attention is greyed out until there are scores); `o` switches between the two. Sorted by attention, the file tree becomes a flat list: files with a flagged line first, then by highest hunk score, files without scores last in their usual order. Each row shows the file name and its folder, dimmed and cut from the start when space runs out. The diff follows the same order, and `]` / `[` too. The order follows new scores, and each named diff keeps its own choice; it is off at launch and not saved, unless `attention.auto_sort` is on: then each diff switches to Attention as soon as new scores arrive for it (from the load or a finished analysis), and the top of the file tree shows "Sorting by attention… Ns" while the analysis runs. Going back to Default order holds until the next new scores.

## Settings

dinoculus reads two TOML files, merged key by key; a higher layer wins:

1. environment variables: `DINOCULUS_EDITOR`, `DINOCULUS_ATTENTION`, `DINOCULUS_ATTENTION_AUTO=1`, `DINOCULUS_ATTENTION_AUTO_SORT=1`
2. user file: `$XDG_CONFIG_HOME/dinoculus/config.toml`, else `~/.config/dinoculus/config.toml`
3. repo file: `<repo root>/.dinoculus/config.toml` (only inside a git repo)
4. defaults: editor `zed`, the lean attention command of the first of `omp` or `claude` found on PATH (none if neither is), `auto = false`, `auto_sort = false`

```toml
[editor]
command = "zed"
[attention]
command = 'omp -p --no-session --no-tools --no-skills --no-rules --no-context-files --no-extensions --no-lsp --no-title --thinking off'
auto = false
auto_sort = false
```

`Cmd+,`, dinoculus > Settings… in the menu bar, or the "Settings" pill at the right of the title strip opens a settings window to change editor command, attention command, run attention after each load, and auto sort by attention once available. Save writes the user file (created if missing, other keys preserved, comments dropped) and applies at once without restart; it never writes the repo file. A field set by an environment variable shows "Overridden by <VAR>", since that variable wins over the file.

`attention.auto = true` runs the attention command after each load. `attention.auto_sort = true` sorts the file tree by attention once scores arrive. A missing file is skipped and unknown keys are ignored. An invalid file prints `dinoculus: <path>: <error>` on stderr and exits 1 before any window opens.

A repo `.dinoculus/config.toml` can set an attention command, which then runs when you trigger the analysis, so it is ignored until you trust it: `dinoculus trust` (needs a terminal) prints the file and asks `Trust it? [y/N]`. Until then, and again whenever the file changes, dinoculus prints `dinoculus: <path> is not trusted, run 'dinoculus trust'` on stderr and opens without the repo layer.
