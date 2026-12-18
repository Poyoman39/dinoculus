# Adapter contract

dinoculus only shows a diff and collects comments. An adapter gives it two shell commands.

## Launch

```
dinoculus --load '<shell cmd>' --submit '<shell cmd>'
dinoculus --load '<shell cmd>' --submit '<shell cmd>' --stdout
dinoculus --load '<shell cmd>'
dinoculus <file>
dinoculus <dir>
git diff | dinoculus
dinoculus
```

Commands run with `sh -c`, cwd = dinoculus's cwd, env inherited, off the UI thread. The load command has no timeout (the loading screen shows the elapsed seconds); other commands time out after 60 s.

With a load command, drafts and the viewed state of files are cached in the system temp directory, keyed on the cwd and the load command, and restored on the next launch of the same review. With [named diffs](#named-diffs), line drafts are cached per diff name.

- `--load` + `--submit`: Send feedback runs `--submit`; dinoculus exits 0 once it succeeds, and the window stays open on failure.
- `--stdout`: with `--submit`, the submit modal shows a 3-segment output toggle: "<stdout> + <submit>" (default), "<stdout>", "<submit>" (labels from [`mode.outputs`](#load)). When the choice includes submit, the `--submit` command runs first; only on its success (or when submit is not chosen) the submission JSON is printed on stdout as in one-shot, then dinoculus quits. A failed submit prints nothing and keeps the window open with the error. Without `--submit`, `--stdout` changes nothing.
- `--load` alone: one-shot (see below).
- `--submit` without `--load`, or `<file>` with `--load` → usage on stderr, exit 2.
- No arguments, stdin a TTY or empty, inside a git working tree: the load command is `'<dinoculus exe>' git-diff`, one-shot. Outside a repo → usage on stderr, exit 2.
- `<dir>`: the load command is `'<dinoculus exe>' folder '<absolute dir>'`, one-shot.
- `<file>`, or no arguments with non-empty stdin: raw input, one-shot. A file read failure is handled like a `--load` failure at startup: shown in the window, `dinoculus: <error>` on stderr, exit 1 once the window is closed.

Raw input whose first non-whitespace character is `{` is a load JSON (same contract as `--load` stdout). Otherwise it is a unified diff, wrapped with the `git-diff` defaults (mode "Local changes", violet, refs head "working tree" base "HEAD") and title = the file name, or `stdin`. Raw input has no load command: no Refresh button.

One-shot (no `--submit`, or `--stdout` with the "<stdout>" output chosen): Send feedback prints the submission JSON (same shape as `--submit` stdin) as one line on stdout, then dinoculus exits 0, so `feedback=$(dinoculus)` returns it. Closing the window without sending exits with no output.

Subcommands: `dinoculus git-diff` prints the load JSON of `git diff HEAD` of the cwd repo; `dinoculus folder <dir>` prints the [folder](#folder) load JSON of `<dir>`; `dinoculus update [--background]` updates dinoculus; `dinoculus trust` trusts the cwd repo's `.dinoculus/config.toml` (see usage); `dinoculus help [<subcommand>]` prints the usage, or a subcommand's; `dinoculus help contract` prints this contract; `dinoculus check` validates a load (see [Checking a load](#checking-a-load)).

`dinoculus --version` prints `dinoculus <version>` on stdout, exit 0. Exit codes: 0 success, 1 load, settings or check failure, 2 usage error.

## `--load`

Run at startup while the window shows a loading state (failure → shown in the window and `dinoculus: <stderr first line>` on stderr, exit 1 once the window is closed) and on the Refresh button, shown only when there is a load command (failure → shown in the panel footer, previous content kept).
Exit 0, stdout = one JSON object:

```json
{
  "version": 1,
  "title": "review-tool",
  "viewer": "johan",
  "mode": {
    "label": "🦖 Agent · review-tool",
    "accent": "violet",
    "empty_hint": "Click + next to a line to comment. Feedback goes to review-tool.",
    "submit_label": "Send feedback",
    "events": []
  },
  "refs": { "head": "review-tool", "base": "origin/main" },
  "diff": "<unified diff text, git diff format, may contain several files>",
  "threads": [
    {
      "id": "PRRT_xxx",
      "path": "src/a.rs",
      "line": 12,
      "side": "RIGHT",
      "resolved": false,
      "comments": [
        { "author": "oziks", "body": "Why?", "created_at": "2026-12-03T10:00:00Z" }
      ]
    }
  ],
  "images": [
    { "path": "assets/icon-16.png", "old": "/abs/path/or/null", "new": "/abs/path/or/null" }
  ],
  "sources": [
    { "path": "src/a.tsx", "old": "/abs/path/or/null", "new": "/abs/path/or/null" }
  ],
  "attention": [
    { "path": "src/a.rs", "hunk": 0, "score": 0.8, "lines": [{ "line": 12, "side": "RIGHT", "reason": "Leaked secret", "detail": "The API key is committed in clear and would reach production logs." }] }
  ],
  "steps": [
    { "step": "contract", "why": "The Review type gains a steps field.", "files": ["src/a.rs"] },
    { "step": "core", "group": "Parsing", "why": "The load parses and orders the steps.", "files": ["src/load.rs"] },
    { "step": "tests", "why": "Covers step ordering.", "files": ["tests/load.rs"] }
  ]
}
```

Required fields (all others optional; a missing required field fails the load):

- top level: `title`, `mode`, plus one of `refs` + `diff`, `diffs`, `folder` (see the last bullet)
- `mode`: `label`, `accent`, `empty_hint`, `submit_label`; `outputs`, when given: `stdout`, `submit`
- `refs`: `head`, `base`
- `threads[]`: `id`, `path`, `side`, `resolved`, `comments`; `comments[]`: `author`, `body`, `created_at`
- `images[]`, `sources[]`: `path`
- `attention[]`: `path`, `hunk`, `score`; `lines[]`: `line`, `side`, `reason`
- `steps[]`: `step`
- `origins[]`: `path`, `hunk`, `origin`
- `diffs[]`: `name`, `refs`, `diff`
- `folder[]`: `path`, `source`

Unknown keys are ignored by dinoculus; `dinoculus check` reports them as warnings.

- `version`: load format version, an integer; absent = the current version. Current: 3 (version 2 adds [`diffs`](#named-diffs), version 3 adds [`folder`](#folder)); older versions are still accepted. A version newer than this dinoculus knows fails the load with `load format <N> is newer than this dinoculus, update it`.
- `title`: window title is `dinoculus — <title>`; also shown in the top strip after the mode pill.
- `mode.accent`: `"violet"` or `"green"` (dinoculus maps to its theme colors; unknown → violet).
- `mode.events`: empty → no event choice; else the event pills shown in the submit modal, first one selected by default. GitHub mode sends `["COMMENT", "REQUEST_CHANGES"]`; pill labels: `COMMENT` → "Comment", `APPROVE` → "Approve", `REQUEST_CHANGES` → "Request changes", other values shown as-is.
- `mode.outputs`: optional, `{ "stdout": "omp", "submit": "GitHub" }`. Labels of the output toggle shown with `--stdout` and `--submit` together; absent → "stdout" and "submit".
- `mode.submit_label`: the submit button reads `<submit_label>` when the `--submit` command will run, otherwise (one-shot) "Print to stdout", with a count badge N = drafts + draft replies + threads marked to resolve. It opens a modal titled with the same label, with an optional general comment, the event choice, Cancel and Submit. Cancel (or a click outside) closes it without sending. Name the destination in `submit_label` (e.g. "Send to GitHub").
- `link`: no longer shown; still accepted and ignored, so older adapters keep working.
- `viewer`: optional. The current user's login, shown as author of draft replies; absent → "You".
- `threads[].line`: null → thread listed under its file in the panel, with no jump. `side`: `RIGHT` = new line number, `LEFT` = old line number.
- `threads[].start_line`: optional. The first line of a multi-line thread, same side as `side`; absent for a single-line thread.
- `threads[].comments[].created_at`: ISO 8601, shown as its date.
- `threads[].id` is opaque to dinoculus.
- `images`: optional. Absolute local files the adapter prepared; `old`/`new` null = the file did not exist on that side. A file listed here gets a preview under its header: Before/After side by side, or a single Added/Deleted pane. Text hunks (e.g. SVG) still show below it.
- `sources`: optional. Absolute local files holding the full old/new content of a changed text file; `old`/`new` null = the file did not exist on that side. Hunks are then highlighted from the whole file; without it, a hunk starting inside a multi-line construct (template literal, block comment) may be mis-highlighted.
- `attention`: optional. A score from 0 to 1 per hunk: `hunk` is the 0-based index of the hunk within that file in `diff`. dinoculus shows 3 levels: below 0.4 nothing, 0.4 to below 0.7 medium, 0.7 and up high. A medium or high hunk gets a thin neutral grey band at the left of its header and lines (fainter for medium, stronger for high), and a mark of the same colour in the diff scrollbar track over its rows. Unknown paths and indexes are ignored. The band only draws the eye: it hides nothing. `lines` (optional) flags lines of that file that must not ship as is (leaked secret, debug output left in, destructive change, obvious bug): `line` and `side` as for threads (`RIGHT` = new line number, `LEFT` = old), `reason` a few words. A flagged line gets an amber hatched band at its left, an amber mark in the diff scrollbar, and its reason at the right end of the line while hovered; `detail` (optional, 1 or 2 sentences on why the line must not ship) shows in a tooltip when hovering that reason; its file gets an amber hatched band in the tree. Unknown lines are ignored.
- `steps`: optional. The guided review: the change split into steps, shown by the Guided choice of the file tree's sort button, one header per step. Each step has `step` (its kind, below), `group` (optional, 1 to 3 words splitting a step into parts), `why` (optional, one sentence), `label` (optional, the section title shown instead of the default English one for its kind, e.g. a translated title; still numbered and uppercased; if entries of the same kind differ, the first one is used) and `files` (paths from `diff`; each file in exactly one entry). Steps are shown in the kind order below; an unknown kind and files listed in no step go to a last "Other" step. Kinds:
  - `contract`: types, interfaces, schemas, public signatures
  - `usage`: callers adapting to a changed API
  - `core`: the actual logic change
  - `ai`: files that steer coding agents: project rules, skills, agent context files (e.g. `.agents/rules/**`, `.agents/skills/**`, `AGENTS.md`, `CLAUDE.md`, `.cursor/rules`, `.omp/**`)
  - `data`: migrations, stored formats
  - `removed`: deleted files, dead code
  - `mechanical`: renames, moves, imports, formatting
  - `tests`: tests
  - `config`: CI, dependencies, tooling and app configuration, feature-flag files
  - `docs`: documentation for humans (agent rules and skills go in `ai`)
  - `translations`: i18n and locale files
  - `generated`: lockfiles, snapshots, generated code
- `attention` and `steps` are computed by the caller; dinoculus never runs an LLM. While computing them, the load command should report progress with [`step: <text>` stderr lines](#progress-steps).
- `origins`: optional. A label per hunk (e.g. where it comes from), shown as a small badge at the end of the hunk's `@@` header: `[{ "path": "src/a.rs", "hunk": 0, "origin": "PR" }]`, `hunk` = 0-based index of the hunk within that file in `diff`. Unknown paths and indexes are ignored; absent = no badges.
- A load needs `refs` + `diff`, a non-empty [`diffs`](#named-diffs), or [`folder`](#folder) (only one of them); otherwise it fails with `unexpected load output: …`.

### Checking a load

`dinoculus check <file>` or `dinoculus check --load '<shell cmd>'` (exactly one) validates a load without opening a window. `<file>` follows the raw input rules of `dinoculus <file>` (load JSON, or a unified diff wrapped with the `git-diff` defaults); a directory is checked as a [folder](#folder) load. `--load` runs the command as dinoculus does (no timeout, `step:` lines ignored) and checks its stdout.

- Errors: everything that fails the load, plus references dinoculus silently drops, checked against the diff (per diff for [`diffs`](#named-diffs), the message names the diff): an `attention` path not in the diff, a `hunk` out of range or a `lines[]` line not in that file on that side; an `origins` path not in the diff or `hunk` out of range; a `steps[].files` entry not in the diff, or a file listed in more than one step; an `images` or `sources` path not in the diff; a top-level `threads`, `attention`, `steps`, `images`, `sources` or `origins` with `diffs` or `folder` (`<key>: ignored at top level with <diffs|folder>`). Threads outside the diff (outdated) and unknown step kinds are valid.
- Each error is one `dinoculus: <message>` line on stderr, all of them listed; exit 1.
- Each unknown key is a `dinoculus: warning: unknown key <path>` line on stderr (e.g. `mode.lable`); the exit code is unchanged.
- A valid load prints nothing on stdout and exits 0.

### Progress steps

Optional. While running, the load command may write progress lines to stderr: `step: <short text>`, one per line (e.g. `step: Fetching PR threads`). The startup loading state then shows `<short text>… Ns` (seconds since the command started) instead of `Running load command… Ns`; each new step line replaces the previous. Step lines are ignored when computing the failure message (first non-empty stderr line among the other lines). Refresh shows no loading state, so steps are only visible at startup.

### Named diffs

Instead of `refs` + `diff`, a load (version 2) may give `diffs`: several named diffs of the same review, switched in the window. dinoculus never computes or merges them.

```json
{
  "version": 2,
  "title": "review-tool",
  "mode": { "label": "🦖 Agent · review-tool", "accent": "violet", "empty_hint": "…", "submit_label": "Send feedback", "events": [] },
  "diffs": [
    { "name": "Local", "refs": { "head": "working tree", "base": "HEAD" }, "diff": "…" },
    { "name": "PR", "refs": { "head": "review-tool", "base": "origin/main" }, "diff": "…", "threads": [] }
  ],
  "selected": "PR"
}
```

- Global (top level): `version`, `title`, `viewer`, `mode`, `selected`. A top-level `threads`, `attention`, `steps`, `images`, `sources` or `origins` is ignored (an error in `dinoculus check`).
- `selected` (optional): the `name` of the diff active at launch; absent, `null` or an unknown name → the first one. Ignored without `diffs`, not re-applied on refresh.
- Per diff (each item of `diffs`): `name` (unique), `refs`, `diff`, `threads`, `images`, `sources`, `attention`, `steps`, `origins`, same meaning and optionality as at the top level.
- The same thread (`threads[].id`) may appear in several diffs, with lines valid in each diff.
- With 2 or more diffs, a segmented control in the top strip (after the title; in a window narrower than 950 px, behind a "⋯" pill left of Settings) shows the names in order, the `selected` one (else the first) active at launch. Clicking a name shows that diff: files, tree, threads, refs, attention, previews, diff stat.
- Line drafts and viewed files are per diff, kept when switching. Draft replies, reply boxes and resolve marks are keyed by thread id and shared by all diffs: a reply typed on a thread in one diff shows on that thread in the others and is sent once. Send feedback sends the drafts of all diffs in one submission; the count badge counts all of them.
- Refresh reloads all diffs, keeps each diff's drafts by name and the active diff by name (first one if it is gone).

### Folder

Instead of `refs` + `diff`, a load (version 3) may give `folder`: plain files reviewed whole, with no diff.

```json
{
  "version": 3,
  "title": "src",
  "mode": { "label": "Folder", "accent": "violet", "empty_hint": "Click + next to a line to comment.", "submit_label": "Send feedback", "events": [] },
  "folder": [
    { "path": "a.rs", "source": "/abs/src/a.rs" }
  ]
}
```

- `folder[].path`: shown in the file tree and header, sent back in comments. `source`: absolute local file dinoculus reads (UTF-8, invalid bytes replaced) while loading; a read failure fails the load.
- Each file shows whole, one line number per line, no +/- signs, colors, hunk headers or diff stat.
- A top-level `threads`, `attention`, `steps`, `images`, `sources` or `origins` is ignored (an error in `dinoculus check`).
- `dinoculus folder <dir>` lists the dir's files with `git ls-files --cached --others --exclude-standard` inside a git working tree (.gitignore respected), else every file under it except `.git`; binary files (a NUL byte in the first 8 KB) are skipped; paths sorted. Title = the dir name.

## `--submit`

Run on Submit in the submit modal (without `--submit`, see one-shot in [Launch](#launch)). stdin = one JSON object, stdout/stderr captured:

```json
{
  "event": "COMMENT",
  "body": "Looks good overall",
  "comments": [
    { "path": "src/a.rs", "line": 12, "side": "RIGHT", "quote": "let x = 1;", "body": "use a const" },
    { "path": "src/a.rs", "start_line": 20, "start_side": "RIGHT", "line": 22, "side": "RIGHT", "quote": "a();\nb();\nc();", "body": "merge these" }
  ],
  "replies": [
    { "thread": "PRRT_xxx", "body": "Fixed in abc123" }
  ],
  "resolve": ["PRRT_yyy"]
}
```

- `event`: the selected event, or null when `mode.events` is empty.
- `body`: the general review comment typed in the submit modal, trimmed, or null when empty.
- `comments[].side`/`line`: RIGHT + new line for added/context lines, LEFT + old line for removed lines. For a comment on a range of lines, `line`/`side` are its last line. `quote` = the line's raw text (tabs kept, not expanded); for a range, the lines' texts joined with `\n`. `body` raw.
- `comments[].start_side`/`start_line`: the first line of a range, same rules as `side`/`line` (a range may start on LEFT and end on RIGHT). Absent for a single-line comment.
- `comments[].diff`: the `name` of the diff the comment is on. Present only when the load used `diffs`.
- Suggested changes: a comment body (draft, reply or thread comment) may contain a ```` ```suggestion ```` fenced block holding the replacement of the commented lines, GitHub's native suggestion format. dinoculus inserts it from the comment editor (Suggest change, Cmd+G) and renders it as a diff of those lines; it is sent unchanged in `body`.
- [Folder](#folder) load: comments have no `side`/`start_side`; `line`/`start_line` are the file's line numbers: `{ "path": "a.rs", "start_line": 3, "line": 4, "quote": "…", "body": "…" }`.
- `replies`: thread replies typed in the thread cards (Cmd+Enter or Submit in a reply box saves a draft reply, shown under the thread with Edit/Delete).
- `resolve`: ids (`threads[].id`) of unresolved threads the user marked with Resolve; the adapter resolves them.
- Exit 0 → sent drafts, replies and resolve marks cleared (in every diff), then dinoculus exits 0.
- Exit ≠ 0 → first non-empty stderr line shown in the footer, drafts kept.

[Back to the README](../README.md)
