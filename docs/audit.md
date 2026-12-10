# dinoculus code audit

Date: 2026-12-10

**Scope.** All of `src/` (28 files, about 8,900 lines), the build files (Cargo.toml, clippy.toml, rust-toolchain.toml, dist-workspace.toml, scripts/release.sh, scripts/linux-build.Dockerfile, .github/workflows/ci.yml) and the docs (README.md, docs/*.md).

**Method.** Read-only. Five auditors each read one slice (review view, rows, panel and UI, core, architecture). This report merges their work. For every medium finding and every claimed bug, the cited lines were opened again and checked. Line numbers below are the checked ones. Nothing was built or run, so the bugs come from reading the code. Default `cargo clippy --all-targets` is clean (0 warnings, run by the core auditor). Pedantic and nursery lints give 254 warnings, few worth acting on (see [Clippy](#clippy)).

**Labels.** `decided, kept` = a deliberate project decision. The report only proposes a simpler way to do the same thing. `known` = a gap already listed in the project memory notes. `(unverified, from reading the code)` = would need running the app to confirm.

## Summary

The code is in good shape for its size. Default clippy is clean, there is no `unwrap`, no dead code and no `allow` attributes, there are no useless comments, and the pure logic (diff, tree, search, badge, markdown, load) lives in small, tested modules. The main weakness is one oversized type: `ReviewView` has 49 fields and lives in a 2183-line file, and six other files reach into it. Most findings are copies of the same small piece of code in two or three places. Almost every fix deletes or moves code. None adds a layer. No finding is rated high.

Top 5 points:

1. Three user-visible bugs: the window title stays "dinoculus" (5.1), a failed submit loses the typed message (5.2), and a footer error never clears (5.3).
2. `src/review.rs` (2183 lines) and `src/rows.rs` (1081 lines) should be split by feature. Step 1 only moves code into modules that already exist (section 4).
3. Several pieces of state logic are copied: per-diff setup in `new` and `apply_review` (3.2), the `build_rows` call (3.1), the row-to-file lookups (2.3), and the side/line rule (2.4).
4. CI never runs on its own, and the release script runs no tests (5.6).
5. The docs describe an older app: vision.md, the adapter contract, README and usage (5.5).

## 1. Rust and gpui practices

### 1.1 `run_shell` timeout kills only `sh`, by starting another process
- Severity: medium
- Evidence: src/command.rs:14-25 (spawn without a process group), src/command.rs:51-56 (`Command::new("kill").arg("-9")`), src/update.rs:150 (already uses `.process_group(0)`)
- Problem: On timeout, the code runs the external `kill -9 <pid>`, which kills only the `sh -c` process. A pipeline or any grandchild survives and keeps the stdout pipe open, so the reader thread (command.rs:30-35) never ends. Starting `kill` is also an extra process when `libc` is already a dependency.
- Simpler fix: Spawn with `.process_group(0)`, as update.rs:150 already does. On timeout call `libc::kill(-(pid as i32), libc::SIGKILL)` (a negative pid means "the whole group") and delete the `Command::new("kill")` block.

### 1.2 `run_shell` writes all of stdin before it reads stdout
- Severity: low (unverified, from reading the code)
- Evidence: src/command.rs:30-35, src/attention.rs:96
- Problem: The thread finishes `write_all` on stdin before `wait_with_output` starts reading stdout. A command that writes more than one pipe buffer (64 KB) before it has read all its input blocks both sides. The attention command has no timeout, so it would hang forever. Today's `omp -p "$(cat)"` reads all its input first, so this does not happen yet.
- Simpler fix: Write stdin in its own `thread::spawn`, so the reader calls `wait_with_output` at once. Do it together with 1.1.

### 1.3 The "save drafts on change" subscription is written three times, in two styles
- Severity: low (architecture auditor: medium; not user-visible)
- Evidence: src/review.rs:934-939 + 164 (`Editor._subscription`), src/review.rs:1032-1037 + 179-182 (`SubmitModal`), src/review.rs:1493-1499 (`create_reply_input`, `.detach()`)
- Problem: The editor, the submit modal and the reply boxes subscribe the same closure. Two of them store the `Subscription` in a field, the third detaches it. `SubmitModal` is a struct that exists only to keep that subscription alive. gpui 0.2.2 drops an entity's listeners when the entity is released, so detaching is just as safe.
- Simpler fix: Subscribe and `.detach()` once inside `create_comment_input`. Then delete `Editor._subscription`, the `SubmitModal` struct (`submit_modal: Option<Entity<InputState>>`), the two copied closures and `create_reply_input`.

### 1.4 `start_attention` and `submit` take a `Window` only to call `spawn_in`
- Severity: low
- Evidence: src/review.rs:1105, 1053; callbacks `finish_attention` (1127) and `finish_submit` (1305) never use the window
- Problem: The `window` parameter is threaded through four call sites (review.rs:356, 1337, 1929, 2112) and panel.rs:500, 523 for nothing.
- Simpler fix: Use `cx.spawn(async move |view, cx| ...)` and drop the parameter. `reload` keeps `spawn_in`, because `apply_review` creates inputs.

### 1.5 `&'static Palette` and `use<>` forced by one `impl` return type
- Severity: low
- Evidence: src/panel.rs:45, 117, 387, 447-449 (`-> Option<impl IntoElement + use<>>`); src/button.rs:68-72; src/rows.rs:317, 361
- Problem: `render_segmented` returns an opaque type that captures the palette borrow. So `render_submit_modal` needs `+ use<>` (a Rust 2024 "precise capture" syntax a beginner will not know), and `&'static Palette` spreads to four functions while every other helper takes `&Palette`.
- Simpler fix: Return the concrete type (`Option<Stateful<Div>>`) and go back to `&Palette` everywhere. Unverified without a build whether anything else needs a change.

### 1.6 Items marked `pub` but used only inside their own file
- Severity: low
- Evidence: src/review.rs:1105 `start_attention`, 848 `extend_selection`, 214 `tree_visible`; src/command.rs:65 `first_line`; src/markdown.rs:13-35, 56 (`SpanStyle`, `Span`, `Block`, `parse_markdown`); src/theme.rs:58, 110 (`DARK`, `LIGHT`). Checked with LSP references and grep by the auditors.
- Problem: `pub` tells the reader "shared API" when it is not.
- Simpler fix: Drop `pub` on these. After 4.4, do the same for every `ReviewView` field.

### 1.7 Work done every frame
- Severity: low (perf work is `decided, kept` on hold until measured)
- Evidence: src/review.rs:2044-2080 (six `String` clones in the title strip); src/review.rs:1835 (`format_window_title` every frame); src/rows.rs:82 (scan from row 0 for the sticky header); src/rows.rs:554-557, src/dim.rs:100-103 (linear scans per visible row); src/markdown.rs:42-48, src/badge.rs:139-149 (re-parse per render, `known`); src/dim.rs:69-91 (hover handler notifies even when dimming is Off)
- Problem: Each item is cheap. The decision is to optimize only after `DINOCULUS_TRACE` shows a cost.
- Simpler fix: Act only where the fix is also simpler: 5.1 deletes the per-frame title; 2.3 replaces the rows.rs:82 scan; declaring `title`, `mode.label`, `refs.head/base`, `link.url/label` as `SharedString` in load.rs turns the clones into refcount bumps; one early `return` in `set_hovered_row` when the mode is Off. Leave the rest.

### 1.8 Small idioms that differ for the same job
- Severity: low
- Evidence:
  - three ways to drop a `Result`: `let _ =` (src/update.rs:135), `drop(..)` (src/trace.rs:168, src/review.rs:914), `.ok();` (src/drafts.rs:61-63, src/command.rs:32-34)
  - byte-by-byte stdin read: src/main.rs:151-156 (`.bytes().collect::<io::Result<Vec<u8>>>()`)
  - impossible fallback: src/theme.rs:208-211 (`try_global(..).map_or(&DARK, ..)`, while main.rs:228 always sets the global first)
  - copied appearance observer: src/loading.rs:15-18 and src/review.rs:284-287
- Problem: A beginner cannot tell whether the different forms mean different things.
- Simpler fix: Use `.ok();` everywhere. Use `read_to_end`. Read the palette with `cx.global::<ActivePalette>().0`. The 4-line observer copy can stay.

## 2. Architecture

### 2.1 `ReviewView` is one type spread over seven files, with 32 `pub` fields
- Severity: medium (architecture auditor: high; kept lower since it is not user-visible)
- Evidence: src/review.rs:184-234 (49 fields, 32 `pub`); `impl ReviewView` in src/dim.rs:40, src/panel.rs:31, src/rows.rs:42, src/search_bar.rs:78, src/sidebar.rs:18, src/review_keys.rs:63
- Problem: Rust hides private fields from sibling modules, so almost every field is `pub` and any file can change any state. To change one feature you must read all 49 fields. `search: SearchBar` and `dimming: Dimming` already show the clean pattern: one feature's state in one sub-struct, owned by its module.
- Simpler fix: Move fields along with the split in section 4. Group a feature's fields only where there are three or more (attention: `attention_scores`, `attention_hovered`, `attention_started`; pulse: `flash`, `flash_count`, `flash_task`). Dropping `pub` everywhere needs the `src/review/` directory (4.4, owner decision).

### 2.2 Features split between their own file and review.rs
- Severity: medium
- Evidence: reply handlers src/review.rs:1177-1240 (only called from src/panel.rs:357, 364, 378, 379); submit modal state src/review.rs:179-182, 1019-1051, render at src/panel.rs:445-528 (drawn at the window root, review.rs:1999, not in the panel); tree src/review.rs:467-488 (only called from src/sidebar.rs:80, 116, 184); search marks src/review.rs:647-694; attention src/review.rs:618-645, 1105-1155, 2104-2126 plus src/rows.rs:32-34, 810-841, 871-920
- Problem: To read "how a reply works" or "how attention works" you open two or three files. search_bar.rs already shows the house pattern: actions, state changes and rendering in one `impl ReviewView` block.
- Simpler fix: Pure moves, listed in section 4 (step 1 for submit, sidebar, search_bar and attention; step 2 for threads). Callers do not change. All moves were checked to have no other caller.

### 2.3 Row lookups are written out in several files; `top_file` copies `get_revealing_file`
- Severity: medium
- Evidence: src/review.rs:542-558 (`top_file`, called from src/rows.rs:81, src/review_keys.rs:106, src/sidebar.rs:21); src/dim.rs:150-160 (`get_revealing_file`); src/review.rs:1705 (`once(Row::File(file)).chain(body)`); header search `position(|row| *row == Row::File(file))` at src/rows.rs:82, src/review.rs:468, 525; "next header" scan at src/rows.rs:92-94, src/review.rs:528-530; `Row::Line` extraction at src/review_keys.rs:135-140, src/search_bar.rs:118-121
- Problem: Both functions map rows to a file with the same match. What differs, exactly:
  - `top_file` scans **backwards** from the top row and returns the first row that maps to a file. It maps `Comment` to its anchor's file and `Thread` to its file through a lookup in `self.threads`. `Editor` gives `None`, so the scan goes on.
  - `get_revealing_file` looks at **one** row. It returns `None` for `Comment`, `Thread` and `Editor`. That is on purpose: hovering a comment must not un-dim the code (dimming decision).
  - rows.rs:82 then scans **forward** from row 0 to find the header of the file `top_file` returned, and rows.rs:92-94 scans for the next header.
- Simpler fix: In `top_file`, keep the backward scan but match only `Row::File(file)`. This deletes the 9-arm match and the thread lookup. `render_sticky_header` gets the header index from the same backward scan (`rposition`), which deletes the forward scan at rows.rs:82. dim.rs keeps its own rule. Put the "next header after X" scan in one helper next to `build_rows` and use it at rows.rs:92-94 and review.rs:528-530. Move `line_anchor` next to `Row` and call it from search_bar.rs:118-121.
- Behaviour check (by reading): `build_rows` puts every row of a file after its `Row::File` header (review.rs:1705). Thread rows exist only for threads with an anchor, which sit under a line of their file (review.rs:1630-1637). General threads (no file) never become rows. A collapsed file has only its header. So the nearest `Row::File` at or before the top is always the same file the old match found, and the change keeps today's behaviour in every case.

### 2.4 The "which side and line is this diff line" rule is written four times; the submission JSON is built by hand
- Severity: medium
- Evidence: src/review.rs:1767-1778 (`describe_position` returns `Side`); src/submit.rs:33-38 (`describe_side` returns the strings `"LEFT"`/`"RIGHT"`); src/panel.rs:531-538 (`format_location`); src/review.rs:908 (`line.new.or(line.old)`); src/submit.rs:40-70 (`build_comment`); src/load.rs:24-29 (`Side` already serializes to `LEFT`/`RIGHT`)
- Problem: Removed lines use the old side, others the new side: the same rule four times, twice with raw strings. `build_comment` assembles an untyped `Value::Object` from two arrays chained through `Option::into_iter().flatten()`, while the load side uses serde structs. `comment.lines[comment.lines.len() - 1]` would panic on an empty slice (unverified whether `slice_lines` can return one).
- Simpler fix: One `get_line_position(line: &DiffLine) -> (Side, Option<u32>)` next to `DiffLine`, with `Side` moved into diff.rs. Use it at the four sites. Replace `build_comment` with `#[derive(Serialize)]` structs that use `Side` and `lines.first()`/`lines.last()`, and `#[serde(skip_serializing_if = "Option::is_none")]` for the start fields.

### 2.5 Draft and viewed persistence: file IO in drafts.rs, the logic in review.rs
- Severity: medium
- Evidence: src/drafts.rs:36-80 (IO only); src/review.rs:262-273, 361-436, 1710-1725, 1731-1735, 1753-1821, tests 2142-2183; src/review.rs:1374-1378 (cursor remapped through a fake draft with an empty body)
- Problem: About 250 lines of pure position conversion and save/restore code sit in the view file. drafts.rs holds four read/write functions. Remapping the cursor through `describe_line(.., String::new())` is a detour through the draft type.
- Simpler fix: Move all of it to drafts.rs (section 4, step 1). Remap the cursor with `get_line_position` (2.4) and `find_line` instead of a fake draft. The `retain` in `drop_changed_viewed` (1710-1725) also deletes from a second set inside its predicate; compute the changed paths first, then remove them from both sets.

### 2.6 `LineRef` and the file/line lookups belong in diff.rs
- Severity: medium
- Evidence: src/review.rs:84-89 (`LineRef`), 1727-1729 (`find_file`), 1737-1751 (`find_line`); src/search.rs:7 (`use crate::review::LineRef`); path-to-index lookup written out at src/review.rs:1513-1515, src/review.rs:1805-1806, src/attention.rs:84-86, src/load.rs:173
- Problem: Pure modules must import the 2183-line view module just for a coordinate type, which creates a search/review cycle. The path-to-index lookup is copied four times.
- Simpler fix: Move `LineRef`, `find_line` and one `find_file_index(files, path)` into diff.rs, and make the four copies call it.

### 2.7 Action wiring sits inside `render`, far from the key bindings
- Severity: low (review auditor: medium)
- Evidence: src/review.rs:1881-1932 (20 `on_action` calls inside `render`, 1824-2000); bindings in src/review_keys.rs:26-43 and src/search_bar.rs:36-43
- Problem: Adding a shortcut means editing two files, and 50 lines of wiring hide the layout in `render` (177 lines).
- Simpler fix: Move the review actions (1900-1931) into review_keys.rs and the search actions (1882-1899) into search_bar.rs, each as one method that takes and returns the root `Div`. `render` calls both inside the existing `.when(self.submit_modal.is_none(), ..)`.

### 2.8 Small UI pieces copied between files
- Severity: low (panel auditor: medium; duplication, not a bug)
- Evidence: Edit/Delete buttons src/rows.rs:646-671 and src/panel.rs:197-219 (same ids, same closures); "+N −M" stats src/sidebar.rs:139-154, src/rows.rs:178-190, src/review.rs:2092-2101; inline comment vs inline thread card chain src/rows.rs:614-631 vs 687-704 (12 identical calls); resolved opacity `0.55` src/rows.rs:702, src/panel.rs:299; chip divider src/button.rs:110-117 vs src/rows.rs:772-779; draft header src/panel.rs:324-341 vs message header 596-611
- Problem: A label, colour or spacing change has to be made in two or three places. The inline thread renderer stays separate from the panel one on purpose (decided, kept); only identical pieces are listed.
- Simpler fix: One `render_comment_actions(anchor, palette, cx)` in panel.rs used by both cards. One `render_diff_stat(added, removed, palette)`. One `render_note_card(id, border_color, palette)` replacing `render_note_row` for the two inline cards. One divider function in button.rs. One `render_message_header`. A `RESOLVED_OPACITY` constant (see 2.9).

### 2.9 Constants live far from their users
- Severity: low
- Evidence: src/rows.rs:36 `VIEWED_OPACITY` (used by src/sidebar.rs:8, 117); src/rows.rs:37 `PULSE_DURATION` (used by src/review.rs:38, 1009); widths src/panel.rs:17 `PANEL_WIDTH`, src/sidebar.rs:13 `TREE_WIDTH` vs src/review.rs:52-54 minimums
- Problem: review.rs imports its timer length from a render file, sidebar.rs imports a style constant from rows.rs, and the width limits of one feature are in three files.
- Simpler fix: `VIEWED_OPACITY` and a new `RESOLVED_OPACITY` in theme.rs. `PULSE_DURATION` next to the `flash` fields. The five widths together next to `resize_card`.

### 2.10 mode.rs mixes the load contract with colours and labels
- Severity: low
- Evidence: src/mode.rs:5-13 (`Mode`, a load-JSON type), 20-33 (`colors`), 35-42 (`describe_event`, only used by src/panel.rs:12); src/mode.rs:8 (`accent: String`, any unknown value silently becomes violet, 21-31)
- Problem: Because of this 42-line file, load.rs depends on theme.rs. A typo in `accent` from an adapter fails silently.
- Simpler fix: Move `Mode` into load.rs, the colour lookup into theme.rs, `describe_event` into panel.rs, and delete mode.rs. Making `accent` an enum is an open decision (see the end).

### 2.11 Repo-root and XDG helpers are duplicated
- Severity: low
- Evidence: `git rev-parse` at src/main.rs:167, src/main.rs:177, src/settings.rs:155; src/settings.rs:146-152 (`get_user_config_path`) vs src/update.rs:159-165 (`get_state_dir`); src/settings.rs:11 (`use crate::update::get_state_dir`)
- Problem: A normal launch runs `git rev-parse` two or three times in three ways. The config module imports the updater just to get a path.
- Simpler fix: One `get_repo_root() -> Option<PathBuf>` used by the three callers. Move `get_state_dir` into settings.rs next to `get_user_config_path`.

### 2.12 Tab expansion is hard-coded twice and must stay in sync
- Severity: low
- Evidence: src/diff.rs:150 (`content.replace('\t', "    ")`), src/review.rs:1589-1593 (`read_source` does the same)
- Problem: Highlight spans line up with diff text only because both places use 4 spaces. Changing one silently misaligns highlighting.
- Simpler fix: One `expand_tabs(text)` in diff.rs called from both.

## 3. Simplicity

### 3.1 `build_rows` takes 7 arguments, its call is copied 3 times, its body nests about 10 levels
- Severity: medium
- Evidence: src/review.rs:1621-1708 (definition); calls at 274-282, 1270-1278, 1407-1415
- Problem: Every argument is a `ReviewView` field, so each call repeats the same 9 lines. The 88-line body is one iterator expression with closures inside `flat_map` inside `chain` inside `then`. At startup rows are built twice: in `new()` (274) and again through `restore_drafts` → `sync_rows`.
- Simpler fix: Make it `fn build_rows(&self) -> Vec<Row>` and call `self.build_rows()` from `sync_rows` and `apply_review`. In `new()`, build rows right after the struct literal (do not start empty and let `sync_rows` fill them: `shift_scroll_top` would then move the top to `rows.len()`). Split the body into one named function per level (file, hunk, line).

### 3.2 `new()` and `apply_review` repeat the per-diff setup
- Severity: medium
- Evidence: src/review.rs:306-311 vs 1387-1392 and 1400; `new()` 237-359 (123 lines), `apply_review` 1345-1421 (77 lines)
- Problem: `tree`, `highlights`, `full_sources`, `expanded_gaps`, `_highlighting` and `attention_scores` are built the same way in both. Adding a per-file cache means editing both; forgetting one is a stale-state bug on Refresh.
- Simpler fix: One `reset_file_state(&mut self, cx)` that runs after `self.review` is set, called from `new()` and from the `!same_diff` branch. This replaces two copies with one.

### 3.3 `render_line` is 180 lines and does three jobs
- Severity: medium
- Evidence: src/rows.rs:357-536 (highlight assembly 385-433, gutter 474-494, open-in-editor overlay 513-534); three identical `HighlightStyle { background_color .. }` builders at 386-394, 406-412, 417-425
- Problem: One function builds syntax, word, search and selection highlights, wires four mouse handlers, draws the gutter and the hover button. Clippy `too_many_lines` flags it.
- Simpler fix: Move 385-433 into `build_line_text(..) -> StyledText` and 513-534 into `render_open_button(..)`. Replace the three builders with one `to_background_highlight(range, color)` next to `style_tokens`. `render_line` drops to about 110 lines.

### 3.4 Settings layering: three structs and a `merge` method for three values
- Severity: medium
- Evidence: src/settings.rs:16-48 (`Layer`, `EditorLayer`, `AttentionLayer`, `merge`), 67-73, 115-125 (`read_env_layer`), 127-144 (blank values filtered twice, at 128 and 136/141)
- Problem: All of it computes `env.or(user).or(repo)` for three fields. The env values are wrapped into a `Layer` only to be unwrapped again.
- Simpler fix: Keep the toml structs (serde needs them). Delete `merge`, `read_env_layer` and `build_settings`, and build `Settings` in `read_settings` with one `or` chain per field, e.g. `read_env("DINOCULUS_EDITOR").or(user.editor.command).or(repo.editor.command).unwrap_or_else(|| DEFAULT_EDITOR.into())`.

### 3.5 `Status` is an enum with a single variant
- Severity: low (three auditors)
- Evidence: src/review.rs:167-169, 207; writes at 916, 1134, 1321, 1340, 1369; read at src/panel.rs:396-398
- Problem: `Status::Failed` is the only variant, so every write wraps and the footer `match`es to unwrap.
- Simpler fix: `error: Option<SharedString>`; delete the enum and the match. Do it with 5.3.

### 3.6 `remeasure_rows` takes an argument almost always equal to the current top; some `cx.notify()` repeat a callee's
- Severity: low (the full re-measure itself is `decided, kept`)
- Evidence: src/review.rs:292, 486, 744, 1202, 1209, 1227 (`remeasure_rows(self.list_state.logical_scroll_top())`), 1300-1303; extra notify at src/review_keys.rs:93 and src/review.rs:876
- Problem: Six callers pass the current top; only `sync_rows` and `apply_review` pass another. Double notifies blur who owns the repaint.
- Simpler fix: `remeasure_rows(&self)` reads the top itself; `sync_rows`/`apply_review` write their two lines directly. Delete notifies that follow a method which already notifies.

### 3.7 Clever one-liners where a plain `if` reads better
- Severity: low
- Evidence:
  - `Option::filter` with a closure that ignores its value: src/review.rs:1106-1109, src/review_keys.rs:97
  - `bool.then_some(..)` used as an early return: src/main.rs:150, src/load.rs:143-145, src/settings.rs:87-90, src/trace.rs:63, src/highlight.rs:90, 128-142 (`HighlightLines::new` built before the `fits` check)
  - `AttentionLevel::from_score`: src/attention.rs:34-38
  - "previous match" written as "next, len−1 times": src/search_bar.rs:97-99
  - regex bound to a temporary to extend its lifetime: src/search.rs:39
  - index juggling with `try_from`: src/rows.rs:319-332
  - `rgba(x << 8 | 0xff)` instead of `rgb(x)`: src/dim.rs:108-112, src/attention.rs:60-62
  - nested `and_then` carrying a tuple: src/main.rs:175-198
  - `panel.len() == 0`: src/review.rs:402
- Problem: Each works, but a Rust beginner has to stop and decode it.
- Simpler fix: Early `if .. { return .. }`; a plain `if/else if` in `from_score`; `step_match(forward: bool)`; `let regex = ..build()?;` then `let regex = &regex;`; `(line as usize).checked_sub(1)`; `rgb(..)` for opaque colours; two `?` lines in a `build_git_diff_load` function; `is_empty()`.

### 3.8 Things that can simply be deleted
- Severity: low
- Evidence:
  - fallbacks for lookups that cannot fail: src/panel.rs:133-142, 154-167 (items are built the same frame from the same maps, 91-111); src/review.rs:1184-1201
  - footer wrapper with a single child: src/panel.rs:399-407
  - unused derives: src/tree.rs:3, 16, 22 (`Debug, PartialEq`, no `==` anywhere)
  - `#[serde(default)]` on `Option` fields: src/load.rs:69-70, src/drafts.rs:25
  - theme fields `transparent` (same in both palettes, src/theme.rs:48, 100) and `green_accent` (equal to `added_text`, 76 vs 80, 128 vs 132)
  - single-use alias and colour copies: src/button.rs:60, 73-75; `let hover = palette.hover;` before `.hover(..)` at src/rows.rs:126, 613, 686, src/button.rs:24 (gpui calls the closure at once, rows.rs:450 already skips the copy)
  - `Outcome::NoReceipt/OtherReceipt/Homebrew` mirroring `Receipt`: src/update.rs:17-30, 235-240
  - test workarounds for `unwrap` although clippy.toml:1-2 allows it in tests: src/load.rs:212-214, 254-256, src/update.rs:288-290 (the `to_version` fallback even hides a typo as 0.0.0)
  - same row looked up three times: src/rows.rs:50, 53, src/dim.rs:55
  - `gpui::Div` / `gpui::Stateful` spelled out although imported: src/rows.rs:867, 1034
- Problem: Each adds lines that do nothing or hide a real invariant.
- Simpler fix: Delete them: index directly (`&self.threads[thread]`, not an `unwrap`, so clippy still passes); merge the footer divs; drop the derives, attributes, alias and copies; `Outcome::Skipped(Receipt)`; `.expect("..")` in tests; one `let kind = self.rows.get(row).copied();`.

### 3.9 Long functions made of two unrelated halves
- Severity: low
- Evidence: src/sidebar.rs:48-160 (`render_tree_row`, folder arm and file arm sharing only `base`); src/panel.rs:312-385 (`render_reply_box`, draft arm and input arm); src/review.rs:262-273 (viewed restore inside `new`, map/filter/map)
- Problem: A reader scrolls through one renderer to find the other.
- Simpler fix: Split along the match arms (`render_folder_row`/`render_file_row`, `render_draft_reply`). Move the viewed restore to drafts.rs as one `filter_map` (section 4).

### 3.10 Reply handlers identify a thread in three ways; positional tuples
- Severity: low
- Evidence: src/review.rs:1177 (`thread: usize`), 1207 (`&str`), 1214 (`String`), 1232 (input entity); clones at src/panel.rs:320, 374-375; tuples at src/review.rs:1080 + 1308 (`sent`), 224 (`expanded_gaps` `(u32, u32)`), 204 (`attention_hovered: Option<(usize, (usize, usize))>`), 1353
- Problem: Four sibling actions take four kinds of key, which forces clones. Readers have to guess what `.0` and `.1` mean.
- Simpler fix: All four take `thread: usize, inline: bool`. Pass `sent_comments`/`sent_replies` as two parameters. Store only the row in `attention_hovered` (the hunk key comes from `self.rows[row]`).

## 4. File splitting

Two files are over the 1000-line rule: src/review.rs (2183) and src/rows.rs (1081). The layout below follows the house pattern: moved methods go into an `impl ReviewView` block in the target file, as dim.rs and search_bar.rs already do. Each function appears in exactly one target. Line ranges are today's.

### 4.1 src/review.rs, step 1: moves into existing modules (no new file)
- Severity: medium
- Evidence: src/review.rs:1-2183
- Problem: The file holds the view, the row model, persistence, submit, attention, highlighting, selection, threads, the title strip and the action wiring.
- Simpler fix: Pure moves, no behaviour change:

| Target | What moves from review.rs (lines) | Approx. size after |
|---|---|---|
| src/drafts.rs (80) | `restore_drafts`, `save_drafts`, `save_viewed` (361-436); viewed restore from `new` (262-273) as `read_viewed_files`; `drop_changed_viewed` (1710-1725); `fingerprint_file` (1731-1735); `remap_comments`, `describe_position`, `describe_line`, `locate_comment` (1753-1821); test module (2142-2183) | ~330 |
| src/submit.rs (156) | `SubmitModal` (179-182, or deleted by 1.3); `choose_event`, `open_submit_modal`, `show_submit_modal`, `close_submit_modal`, `submit` (1019-1103); `finish_submit` (1305-1324); plus `render_submit_modal` from src/panel.rs:445-528 | ~350 |
| src/attention.rs (130) | `SPINNER_FRAMES` (58); `build_attention_marks` (618-645); `start_attention`, `finish_attention`, `hover_attention` (1105-1155); `render_attention_pill` (2104-2126) | ~240 |
| src/highlight.rs (365) | `FullSource` (135-139); `spawn_highlighting`, `read_source` (1538-1593) | ~430 |
| src/diff.rs (389) | `LineRef` (84-89); `find_file` (1727-1729); `find_line` (1737-1751) | ~415 |
| src/scrollbar.rs (252) | `render_scrollbar_for`, `drag_scrollbar` (589-616); `release_scrollbar` (696-701) | ~290 |
| src/search_bar.rs (219) | `build_search_marks` (647-694); search `on_action` chain from `render` (1882-1899) | ~290 |
| src/sidebar.rs (239) | `reveal_file`, `toggle_folder`, `toggle_tree` (467-488); `build_file_tree` (1442-1445) | ~265 |
| src/review_keys.rs (140) | review `on_action` chain from `render` (1900-1931). `line_anchor` (review_keys.rs:135-140) moves the other way, next to `Row` | ~165 |

Result: review.rs about 1500 lines. `render_attention_pill` uses `render_pill`, which stays with the title strip; attention.rs imports it.

### 4.2 src/review.rs, step 2: new files for clearly named features
- Severity: medium
- Evidence: src/review.rs (after 4.1)
- Problem: After step 1 the file is still about 1500 lines.
- Simpler fix: Four new sibling files, each a feature with a plain name. Pure moves:

| New file | What moves from review.rs (lines) | Approx. size |
|---|---|---|
| src/title_strip.rs | `APP_ICON` (72-77); `format_window_title` (1424-1426); `render_title_strip` (2004-2102); `render_pill` (2129-2140) | ~125 |
| src/selection.rs | `Selection`, `TextSelection` (111-133); `start_selection` through `find_selected_lines`, including `copy_selected_text` and `comment_clicked_line` (778-901) | ~150 |
| src/comments.rs | `Comment` (105-108); `Editor` (159-165); `open_editor` (763-776); `show_editor` (924-952); `delete_comment`, `toggle_badge_label`, `toggle_badge_decoration` (954-985); `close_editor`, `save_editor` (1242-1267) | ~115 |
| src/threads.rs | `PlacedThread` (171-177); `edit_reply`, `delete_reply`, `save_reply`, `cancel_reply` (1177-1240); `place_threads` (1503-1536); `thread_order` (1613-1619) | ~115 |

Result: review.rs about 1000 lines; the deletions of section 3 (3.1, 3.2, 3.5, 5.1) bring it under. The panel auditor proposed panel.rs for the reply handlers; threads.rs is chosen so state and handlers of threads live together, and panel.rs keeps only rendering.

Optional, small, only if review.rs is still too long:

| Optional file | What moves (lines) | Size |
|---|---|---|
| src/input.rs | `COMMENT_MAX_ROWS` (57); `render_input`, `render_comment_input`, `create_comment_input`, `create_reply_input` (1447-1501) | ~55 |
| src/expand.rs | `EXPAND_STEP` (56); `GapLines` (141-152); `Direction` (154-157); `gap_lines`, `expand_gap` (560-587); `split_gap` (1595-1611) | ~75 |
| src/resize.rs | `TREE_MIN_WIDTH`, `PANEL_MIN_WIDTH`, `DIFF_MIN_WIDTH` (52-54); `ResizedCard`, `CardResize` (61-70); `start_resize`, `resize_card`, `render_resize_handle` (703-761) | ~75 |

What stays in review.rs: `Commands`, `Row`, `line_anchor`; the `ReviewView` struct and `new`; the row model (`sync_rows`, `remeasure_rows`, `shift_scroll_top`, `build_rows`); navigation (`snap_diff_scroll`, `top_file`, `locate_line`, `scroll_to_line`, `reveal_line`, `open_in_editor`); collapse/viewed toggles (490-540); `diff_line`, `slice_lines`, `pending_count`; the load cycle (`reload`, `apply_load`, `apply_review`); `render`.

### 4.3 src/rows.rs: three files by responsibility
- Severity: medium
- Evidence: src/rows.rs:1-1081
- Problem: The file holds file-level rows, diff code lines and inline notes.
- Simpler fix: Pure moves, all `impl ReviewView` blocks like today:

| Target | What moves from rows.rs (lines) | Approx. size |
|---|---|---|
| src/rows.rs (stays) | consts `PREVIEW_HEIGHT` (35), header paddings (38-40); `render_row` (43-74); `render_sticky_header` (76-114); `render_file_header` (116-202); `render_preview` (204-232); `get_header_top_padding` (859-865); `render_viewed_toggle` (932-963); `render_image_pane` (965-1017); `describe_row` (1068-1081) | ~340 |
| src/diff_lines.rs (new) | consts `MARKER_WIDTH` .. `LINE_HEIGHT` (26-30); `render_hunk_header` (234-253); `render_gap_row` (255-310); `render_expanded_line` (312-355); `render_line` (357-536); `line_spans` (538-545); `render_markers` (547-598); `render_number` (1019-1028); `render_marker` (1030-1045); `style_tokens` (1047-1060); `find_text_index` (1062-1066) | ~420 |
| src/inline_notes.rs (new) | `NOTE_WIDTH` (31); `render_inline_comment` (600-674); `render_inline_thread` (676-732); `render_editor` (734-808); `render_pulse` (843-856); `render_note_row` (867-869) | ~230 |
| src/attention.rs | `ATTENTION_BAR_WIDTH`, `ATTENTION_SEGMENTS`, `ATTENTION_HINT` (32-34); `render_attention_bar` (810-841); `render_attention_tooltip` (871-920) | +~85 |
| src/badge.rs | `render_badge_chip` (922-930) | +~10 |
| src/theme.rs | `VIEWED_OPACITY` (36) | +1 |
| src/review.rs | `PULSE_DURATION` (37), next to the `flash` fields | +1 |

`GUTTER_WIDTH` and `render_gap_row` cross files after the split. With step 1 and 4.3, attention lives in one file (2.2).

### 4.4 Move the `impl ReviewView` files into `src/review/`
- Severity: low, `Owner decision`
- Evidence: src/review.rs:184-234 (32 `pub` fields); src/main.rs:6, 15-18, 21, 23 (module declarations)
- Problem: Sibling modules cannot see private fields, which is why 32 fields are `pub` (2.1).
- Simpler fix: Make dim, panel, rows, sidebar, search_bar, review_keys and the new step 2 files child modules of `review` (`src/review/rows.rs`, declared with `mod rows;` in review.rs). Child modules see the parent's private items, so every `ReviewView` field and helper used only by them can lose `pub`. No new type. Trade-off: one reorganisation that moves about 12 files and touches every `use crate::..` path, in exchange for real encapsulation. Do it as its own commit after steps 1 and 2, or not at all.

## 5. Other (bugs, fragile code, UX, tooling, docs)

### 5.1 The window title never shows the review title
- Severity: medium (user-visible regression)
- Evidence: src/main.rs:216 (window opens titled `"dinoculus"`); src/review.rs:305 (`window_title` set to the formatted title in `new`); src/review.rs:1835-1839 (title set only when it differs from `window_title`)
- Problem: Since the async initial load, `ReviewView` starts with `window_title` already equal to the wanted title, so the first render never calls `set_window_title`. The OS title (Window menu, Mission Control, app switcher) stays "dinoculus" until a Refresh changes the title. (unverified, from reading the code)
- Simpler fix: Call `window.set_window_title(&format_window_title(&review.title))` once in `new` and once in `apply_review`. Delete the `window_title` field and lines 1835-1839. This also removes one allocation per frame.

### 5.2 A failed submit loses the typed message
- Severity: medium (data loss)
- Evidence: src/review.rs:1054-1058 (`submit_modal.take()`), 1091 (`save_drafts` after the take), 1321 (`Err` arm only sets the status); early return at 1059-1063
- Problem: `submit` takes the modal before the command runs, so `save_drafts` no longer sees the message, and a failure only sets the footer error. The general comment the user typed is gone from the screen and from the drafts file. The early return (for example when a Refresh removed every pending comment while the modal was open) drops it the same way. (unverified, from reading the code)
- Simpler fix: Read the modal text without taking it, and set `self.submit_modal = None` only on success (in `finish_submit`'s `Ok` arm and on the stdout path). The `Err` arm then leaves the modal open with its text. Nothing new is needed.

### 5.3 A footer error never clears after a later success
- Severity: medium (user-visible)
- Evidence: src/review.rs:1092 (the only `self.status = None`, in `submit`); errors set at 916 (editor launch), 1134 (attention), 1340 (load), 1369 (dropped drafts notice); footer src/panel.rs:396-398, 417 (`.truncate()`)
- Problem: Once a refresh, attention run or editor launch fails, the red message stays even after a later success. The "N draft comment(s) dropped" notice uses the same red error style. A long stderr line is truncated.
- Simpler fix: Clear the error where a new attempt starts: `reload` (1157), `start_attention` (1105), `open_in_editor` (903), next to the reset in `submit`. Whether a notice should look different from an error is an open decision.

### 5.4 Non-ASCII file names break path parsing
- Severity: medium (unverified, from reading the code)
- Evidence: src/diff.rs:117-135 (`parse_path`), src/main.rs:179 (`git diff HEAD --no-color --no-ext-diff`)
- Problem: With git's default `core.quotePath=true`, `é.txt` appears as `+++ "b/\303\251.txt"`. None of the prefixes match (`" b/"` is not in `"b/`), so the whole header becomes the file path.
- Simpler fix: Run `git -c core.quotePath=false diff HEAD ..` in `print_git_diff_load`. Stripping quotes in `parse_path` for adapter diffs is optional.

### 5.5 Docs describe an older app
- Severity: medium (the adapter contract is a promise to other scripts)
- Evidence:
  - docs/adapter-contract.md:33 ("before the window opens; failure → stderr, exit 1") and :21; code opens the window first: src/main.rs:227-233
  - README.md:71 and docs/usage.md:38 ("drafts stay in memory"); drafts are saved to `$TMPDIR` (src/drafts.rs:36-65); the contract's silence on the cache is `known`
  - README.md:81-83 credits a text input from GPUI's `examples/input.rs` that no longer exists (all inputs are gpui-component `InputState`)
  - keys not documented in docs/usage.md: src/review_keys.rs:26-43 (j/k/n/N/[/]/c/Enter/v/d/Cmd+Enter), src/search_bar.rs:36-43 (Cmd+G, Shift+Cmd+G, Alt+Cmd+C/W/X)
  - docs/vision.md:42-60 ("Clarity" list) and 64-74 ("Priorities"): almost every item is shipped, and the line refs point to moved or deleted code (`src/input.rs:54`, `src/main.rs:111`, `src/trace.rs:62`); vision.md:52 is `known`
- Problem: Users and adapter authors read wrong promises; the keyboard features cannot be discovered.
- Simpler fix: Reword adapter-contract.md:33 and :21 ("runs at startup while the window shows Loading; failure is shown in the window and printed to stderr, exit 1 once the window is closed"). Replace "in memory" with "restored after a crash or relaunch of the same review". Add one shortcut list to usage.md. Delete the README Credits section. In vision.md delete the shipped items and the Priorities table, keep the still-true speed risks without line numbers.

### 5.6 CI never runs on its own; the release script runs no tests
- Severity: medium
- Evidence: .github/workflows/ci.yml:3-4 (only `workflow_dispatch`), .github/workflows/ci.yml:26 (`cargo build` after clippy and before test), scripts/release.sh:25 (`cargo clippy --quiet -- -D warnings`, no `--all-targets`, no `cargo test`)
- Problem: Nothing checks pushes or PRs. The only enforced gate does not lint tests or run them, so a release can ship with broken tests.
- Simpler fix: Add `push: branches: [main]` and `pull_request` triggers; delete the `cargo build` step. In release.sh run `cargo clippy --all-targets --locked -- -D warnings && cargo test --locked`.

### 5.7 Editor setting cannot take arguments and opens paths relative to the cwd
- Severity: low (unverified, from reading the code)
- Evidence: src/review.rs:903-913 (`Command::new(&get_settings().editor).arg(location)`), docs/usage.md:56, 70-71
- Problem: `code -g` or `zed --wait` fail with "cannot run", since the setting is used as a program name. The path is repo-relative but resolved from dinoculus's cwd, so a launch from a subdirectory opens the wrong file.
- Simpler fix: Run it through `sh -c` like every other command, and prefix the path with the repo root from `get_repo_root` (2.11).

### 5.8 Escape closes the search bar only while its input has focus
- Severity: low (unverified, from reading the code)
- Evidence: src/search_bar.rs:181-182 (`Escape` listener on the bar, only bound in the "Input" context), src/review.rs:297-298
- Problem: If focus leaves the search input while the bar stays open, Escape no longer closes it. Related to the `known` open question about Escape in a reply input.
- Simpler fix: Bind `escape` to a `CloseSearch` action with context `"Review && !Input"` next to the other search keys, and delete the listener on the bar.

### 5.9 Boolean environment variables are read two ways
- Severity: low
- Evidence: src/settings.rs:122 (`== "1"`), src/update.rs:109-111 (non-empty and not `"0"`)
- Problem: `DINOCULUS_ATTENTION_AUTO=true` silently does nothing.
- Simpler fix: One rule for both, through `read_env` in settings.rs.

### 5.10 Names that break the naming rules or mislead
- Severity: low
- Evidence and fix (rename after an LSP references check; pure renames, one commit):

| Where | Now | Rename to | Why |
|---|---|---|---|
| src/review.rs:455 | `diff_line` | `get_diff_line` | no verb |
| src/review.rs:463 | `pending_count` | `count_pending` | no verb |
| src/review.rs:542 | `top_file` | `get_top_file` | no verb |
| src/review.rs:560 | `gap_lines` | `get_gap_lines` | no verb |
| src/review.rs:1613 | `thread_order` | `get_thread_order` | no verb |
| src/review.rs:987 | `locate_line` | `expand_to_line` | sounds like a read, but it expands the file |
| src/review.rs:998 | `reveal_line` | `pulse_line` | same job as `scroll_to_line` plus a pulse |
| src/review.rs:1589 | `read_source` | `read_full_source` | a second `read_source` exists in main.rs:137 |
| src/review.rs:159, 763, 924 | `Editor`, `open_editor`, `show_editor` | `CommentEditor`, `open_comment_editor`, `show_comment_editor` | clash with `open_in_editor` (`known`) |
| src/review.rs:34, review_keys.rs:19 | action `Copy` | `CopySelection` | same name as the `Copy` trait |
| src/review_keys.rs:121, 135 | `cursor_row`, `line_anchor` | `find_cursor_row`, `get_line_anchor` | no verb |
| src/rows.rs:538 | `line_spans` | `get_line_spans` | no verb |
| src/dim.rs:94, 150 | `get_revealed_file`, `get_revealing_file` | `get_hovered_file`, `get_row_file` | one letter apart, different meaning |
| src/theme.rs:174, 208 | `color_of`, `active` | `get_token_color`, `get_palette` | no verb |
| src/mode.rs:21 | `colors` | `get_mode_colors` | no verb |
| src/command.rs:65 | `first_line` | `find_first_line` | no verb |
| src/main.rs:148, 160, 166 | `piped_stdin`, `file_title`, `default_load_command` | `read_piped_stdin`, `get_file_title`, `get_default_load_command` | no verb |
| src/load.rs:113, 137 | `local_changes_load`, `unexpected_load_output` | `build_local_changes_load`, `format_load_error` | no verb |
| src/load.rs:48-53, 75-79 | `ImagePair`, `Preview` | `PathPair` (one type) | also used for text sources |
| src/submit.rs:5-14 | `DraftComment`, `DraftReply` | `SentComment`, `SentReply` | "draft" already means the saved cache |
| src/panel.rs:20-29 | `CommentsHint`, `ThreadsNote` | `CommentsEmpty`, `ThreadsEmpty` | same concept, two names |
| src/panel.rs:94, 101 | `CommentGroup(usize)`, `ThreadGroup(usize)` | `CommentGroup { file }`, `ThreadGroup { first_thread }` | different index kinds |
| src/scrollbar.rs:133, src/highlight.rs:83, 128, src/review.rs:441, src/rows.rs:428 | `wait`, `fits`, `shift`, `press_layout` | `delay`, `short_enough`, `snap`, `press_text_layout` | variables start with a verb |
| src/button.rs:75 | `hover` | `selected_bg` | used as the selected background |
| src/command.rs:36 | `received` | `outcome` | too close to `receiver` (clippy `similar_names`) |
| src/review.rs:225 | `_highlighting` | `highlighting` | it is written by name (clippy `used_underscore_binding`) |
| src/sidebar.rs | `render_sidebar_toggle`, file `sidebar.rs` | `render_tree_toggle`, `tree_card.rs` | everything else calls it "tree" |

### 5.11 Four tricky spots with no explanation (proposal, needs the owner's OK)
- Severity: low
- Evidence: src/review.rs:438-453 (`snap_diff_scroll`, rounds the scroll to device pixels because of the glyph cache); src/review.rs:1428-1440 (`shift_scroll_top`); src/highlight.rs:227-265 (`build_theme` stores a token index in a colour's red channel); src/markdown.rs:62-82, 103-150 (`None` = container ended, empty `Vec` = skip)
- Problem: The code has no comments at all, which is good. These four cannot be understood from the code alone, and someone could "simplify" them away.
- Simpler fix: The auditors propose one doc line on each, under the owner's rule that allows doc comments on genuinely complex code. Needs the owner's OK.

### 5.12 The inline comment's Edit button does what a click on the card does
- Severity: low
- Evidence: src/rows.rs:632-636 (card click opens the editor), src/rows.rs:653-661 (Edit button does the same)
- Problem: Two paths for one action. It may be on purpose, for discoverability.
- Simpler fix: Delete the inline Edit button if it is not wanted (open decision).

### 5.13 Cache file names and pinned versions
- Severity: low
- Evidence: src/drafts.rs:44-50 (`DefaultHasher` of the cwd, `known`); rust-toolchain.toml:2 and scripts/linux-build.Dockerfile:1 (Rust 1.99.1); dist-workspace.toml:5, scripts/linux-build.Dockerfile:5, docs/releasing.md:7 (dist 0.34.0)
- Problem: `DefaultHasher` is not stable across Rust releases and the cwd is in the key, so a toolchain bump or a launch from a subdirectory loses drafts and viewed state (`known`). Pinned versions are `decided, kept`, but they are written in two or three files, and a bump that misses one builds Linux with another toolchain.
- Simpler fix: If the cache is fixed, key it on the repo root. For versions, drop the number from docs/releasing.md and point to dist-workspace.toml; have release.sh check that the Dockerfile and rust-toolchain.toml agree.

## Clippy

Default (`cargo clippy --all-targets`): clean, 0 warnings from dinoculus. Only a future-incompatibility note for `block v0.1.6` and `proc-macro-error2 v2.0.1`, pulled in by gpui.

Pedantic and nursery (`-W clippy::pedantic -W clippy::nursery`): 254 warnings on the binary.

| Lint | Count | Act? |
|---|---:|---|
| unreadable_literal | 114 | No: `0xRRGGBB` colours |
| needless_pass_by_ref_mut | 29 | No: gpui callback signatures |
| semicolon_if_nothing_returned | 28 | No: formatting |
| missing_const_for_fn | 14 | No |
| derive_partial_eq_without_eq | 12 | No |
| use_self | 9 | Optional (settings.rs:37-38 goes away with 3.4) |
| redundant_closure_for_method_calls | 8 | Yes |
| cast_precision_loss | 6 | No: pixel maths |
| too_many_lines | 4 | Yes |
| map_unwrap_or | 4 | Yes |
| needless_pass_by_value | 3 | Partly |
| option_if_let_else | 3 | No: `map_or_else` reads worse |
| ignored_unit_patterns | 3 | No |
| cast_possible_truncation / cast_sign_loss | 3 / 3 | Check once (attention.rs:61, 73, review.rs:2118) |
| unused_self | 2 | Yes |
| single_match_else | 2 | No |
| borrow_as_ptr | 2 | No: FFI in trace.rs |
| format_collect | 1 | No |
| struct_excessive_bools | 1 | No (markdown parser state) |
| used_underscore_binding | 1 | Yes |
| similar_names | 1 | Yes |
| unnecessary_debug_formatting | 1 | Yes |
| suboptimal_flops, duration_suboptimal_units, assert_is_empty | 1 each | No |

Lints worth acting on:
1. `too_many_lines`: src/review.rs:237 (`new`), src/review.rs:1824 (`render`), src/rows.rs:357 (`render_line`), src/sidebar.rs:48 (`render_tree_row`). Covered by 2.7, 3.2, 3.3, 3.9.
2. `unused_self`: src/review.rs:589 (`render_scrollbar_for`), src/review.rs:749 (`render_resize_handle`). Make them free functions; `&self` suggests they read view state.
3. `redundant_closure_for_method_calls`: src/panel.rs:244, 500, src/review.rs:2061, src/rows.rs:522, 594, 652, 853, src/scrollbar.rs:128. Write `Type::method` instead of `|x| x.method()`.
4. `map_unwrap_or`: src/diff.rs:236-240, src/panel.rs:133, 138, 260. `.map_or(a, f)`, one call instead of two.
5. `needless_pass_by_value`: src/load.rs:137 can take `&serde_json::Error`; src/submit.rs:40 goes away with 2.4.
6. `used_underscore_binding` and `similar_names`: the two renames in 5.10.
7. `unnecessary_debug_formatting`: src/trace.rs:200, print `path.display()` instead of `{path:?}`.

## What is good

- Default clippy is clean, `unwrap_used`/`expect_used` are denied, `cargo fmt --check` passes, and every dependency is used.
- No dead code, no `allow` attributes, no useless comments, no `data` names; most functions follow `get_`/`find_`/`build_`/`render_`.
- Pure logic lives in small UI-free modules (diff, tree, search, badge, markdown, load, settings), with a few focused tests on the tricky parsing, as the owner wants.
- `SearchBar` and `Dimming` show the right pattern: a feature owns a sub-struct with private fields and its own `impl ReviewView`.
- One shell runner (`command::run_shell`) for every adapter command; errors flow as `Result<_, String>` to stderr or the footer.
- Async work follows one pattern (background task, then `view.update(..).ok()`), so a closed view is handled.
- Readable lookup tables instead of branches: `DIM_MODES`, `OPTION_LABELS`, the gap-row buttons.
- update.rs separates pure, tested decisions from I/O; the background updater is locked, rate-limited and time-boxed.

## Prioritised action list

"Pure" = moves or renames only, no behaviour change; put each in its own commit.

| # | Action | Findings | Severity | Effort | Risk |
|---|---|---|---|---|---|
| 1 | Set the window title in `new`/`apply_review`, delete `window_title` | 5.1 | medium | S | low |
| 2 | Keep the submit modal open with its text until success | 5.2 | medium | S | low |
| 3 | Replace `Status` with `error: Option<SharedString>` and clear it when an attempt starts | 5.3, 3.5 | medium | S | low |
| 4 | Run `git diff` with `core.quotePath=false` | 5.4 | medium | S | low |
| 5 | Kill the process group on timeout; write stdin on its own thread | 1.1, 1.2 | medium | S | low |
| 6 | Read settings with one `or` chain per field | 3.4 | medium | S | low |
| 7 | `build_rows(&self)`, `reset_file_state`, `remeasure_rows(&self)` | 3.1, 3.2, 3.6 | medium | M | medium |
| 8 | `top_file` matches only `Row::File`; one header helper; `line_anchor` next to `Row` | 2.3 | medium | S | low |
| 9 | One side/line rule; serde structs for the submission | 2.4 | medium | M | medium |
| 10 | One subscription in `create_comment_input`; delete `SubmitModal` and `_subscription` | 1.3 | low | S | low |
| 11 | Delete dead weight and clever one-liners | 3.7, 3.8, 1.8, 2.12 | low | M | low |
| 12 | Merge copied UI pieces and constants | 2.8, 2.9 | low | M | low |
| 13 | Extract parts of `render_line`; split two-halves functions | 3.3, 3.9 | medium | M | low |
| 14 | Pure: step 1 moves of review.rs (drafts, submit, attention, highlight, diff, scrollbar, search_bar, sidebar, review_keys) | 4.1, 2.2, 2.5, 2.6, 2.7 | medium | M | low |
| 15 | Pure: rows.rs split (rows, diff_lines, inline_notes, attention, badge) | 4.3 | medium | M | low |
| 16 | Pure: step 2 new files (title_strip, selection, comments, threads) | 4.2, 2.1 | medium | M | low |
| 17 | Pure: move `Mode`/colours/labels and delete mode.rs; `get_repo_root`, `get_state_dir` in settings.rs | 2.10, 2.11 | low | S | low |
| 18 | Thread keys, tuples, `&Palette`, `cx.spawn`, `pub` cleanup | 3.10, 1.4, 1.5, 1.6 | low | M | medium |
| 19 | Pure: renames | 5.10 | low | M | low |
| 20 | Fix README, usage, adapter contract, vision | 5.5 | medium | S | low |
| 21 | CI triggers; release.sh runs tests | 5.6 | medium | S | low |
| 22 | Clippy pedantic fixes worth acting on | Clippy | low | S | low |
| 23 | Editor via `sh -c` and repo root; one env-bool rule; Escape for search | 5.7, 5.9, 5.8 | low | S | medium |
| 24 | Version checks in release.sh; repo-root cache key if wanted | 5.13 | low | S | low |

## Open decisions for the owner

1. `src/review/` directory (4.4): one reorganisation of about 12 files, in exchange for dropping `pub` on all 32 fields.
2. `accent` as a serde enum (`Green`, `Violet`): a bad value becomes a load error instead of a silent violet (2.10). Unverified whether rexomp ever sends another value.
3. Should notices ("N draft comments dropped") look different from errors in the footer (5.3)?
4. Keep or delete the inline comment's Edit button (5.12).
5. Allow the four doc comments of 5.11.
6. Rename sidebar.rs to tree_card.rs (or merge tree.rs into it) (5.10).
7. Dockerfile toolchain: keep the pinned copy with a check, or `FROM rust:bookworm` and let rustup read rust-toolchain.toml (downloads the toolchain each run) (5.13).
8. Do `is_`/`has_` boolean variable names (e.g. `has_comment` src/rows.rs:553, `is_code` src/dim.rs:57) count as variables starting with a verb? Not renamed in 5.10 until decided.

## Appendix

### Module map

| File | Lines | Responsibility | Name matches? |
|---|---|---|---|
| main.rs | 273 | CLI, input source, `git-diff` subcommand, window, async first load | yes |
| review.rs | 2183 | `ReviewView` plus everything not elsewhere | name yes, scope far too broad |
| rows.rs | 1081 | Renders each diff-list row and the sticky header | partly: `Row` and `build_rows` are in review.rs |
| panel.rs | 623 | Right panel **and** the submit modal | partly |
| sidebar.rs | 239 | File-tree card + title-bar toggle | partly: everything else says "tree" |
| tree.rs | 202 | File-tree model, tested | yes |
| dim.rs | 160 | Dim mode, hover-to-undim | yes |
| search.rs | 71 | Regex matches over diff lines | yes |
| search_bar.rs | 219 | Search actions, `SearchBar` state, bar | yes |
| review_keys.rs | 140 | Actions, key bindings **and** cursor navigation | partly |
| load.rs | 321 | Load-JSON types, parsing, local-changes wrapper | yes |
| loading.rs | 63 | `LoadingView` | yes, one letter from load.rs |
| diff.rs | 389 | Unified-diff parser, word changes, gap maths | yes |
| highlight.rs | 365 | syntect highlighting | yes |
| attention.rs | 130 | Attention model, prompt, command | yes, but its UI is in review.rs and rows.rs |
| badge.rs | 265 | Comment badge parse/build/render | yes |
| markdown.rs | 349 | Markdown parse + render | yes |
| drafts.rs | 80 | Cache paths + JSON IO for drafts and viewed | partly: the logic is in review.rs |
| submit.rs | 156 | Submission JSON | yes |
| command.rs | 67 | `run_shell` with timeout | yes |
| settings.rs | 214 | Config layers, trust | yes |
| update.rs | 325 | Self-update **and** `get_state_dir` | mostly |
| theme.rs | 211 | Palettes, layout constants, gpui-component theme | yes |
| mode.rs | 42 | Load `Mode` + accent colours + event labels | mixed |
| button.rs | 123 | Buttons, segmented control | yes |
| scrollbar.rs | 252 | Overlay scrollbar and marks | yes |
| trace.rs | 319 | `DINOCULUS_TRACE` frame timing | yes |
| dock_icon.rs | 17 | macOS Dock icon | yes |

### ReviewView state ownership (src/review.rs:184-234)

| Concern | Fields | Notes |
|---|---|---|
| Inputs | `commands`, `review`, `trace` | `review.attention`/`review.sources` are read only when a review is applied |
| Diff list (derived) | `rows`, `list_state`, `viewport_width`, `pending_reveal` | `rows` is rebuilt by hand with `sync_rows`; full re-measure `decided, kept` |
| Highlight caches | `highlights`, `full_sources`, `_highlighting`, `expanded_gaps` | two parallel per-file vectors filled by one task |
| Drafts (persisted) | `comments`, `editor`, `replies`, `threads`, `submit_modal`, `drafts_path`; `selected_event` (not persisted) | two reply inputs per thread `decided, kept` |
| Viewed / collapse | `viewed_files` (+ `viewed_path`), `collapsed_files`, `collapsed_folders`, `tree` | `collapsed_files` starts as a copy of `viewed_files`, then drifts on purpose |
| Cursor / selection / pulse | `cursor`, `selection`, `text_selection`, `flash`, `flash_count`, `flash_task` | |
| Background jobs | `sending`, `loading`, `attention_started`, `status` | `status` is a one-variant enum (3.5) |
| Attention | `attention_scores`, `attention_hovered` | the hunk half of `attention_hovered` can be derived from `rows` |
| Layout / drag | `tree_visible`, `tree_width`, `panel_width`, `card_resize`, `scroll_drag`, `tree_scroll`, `panel_scroll` | |
| Owned sub-states | `search: SearchBar`, `dimming: Dimming` | the right pattern |
| Window plumbing | `window_title`, `focus_handle`, `_focus_lost`, `_appearance`, `_bounds` | `window_title` is derivable and causes 5.1 |

### Project memory notes found out of date (outside the repo)

- async-initial-load: says `ReviewView` sets the title on render; it does not (5.1).
- diff-keyboard-nav: says key context `Review && !TextInput`; the code uses `Review && !Input` (src/review_keys.rs:24).
- sticky-file-header: lists the `top_file`/`get_revealing_file` duplicate; update once 2.3 is done.
