# Notes

![Notes library and editor](docs/images/notes.png)

**knave-notepad** is a markdown and plain-text editor built with
[Knave UI](https://github.com/knave-de/knave-ui). Its package and binary are
`knave-notepad`; its window and desktop launcher are named **Notes**.

Notes combines an autosaving library with a tabbed filesystem editor. The
permanent **Library** tab contains managed notes and files you add explicitly.
Each editor window keeps its own tabs and caret, selection, and scroll positions.
Windows displaying the same document share its text and edit history.

## Run and install

Requires Rust edition 2024, Linux with Wayland or X11, a working wgpu adapter,
and access to crates.io and the pinned Knave UI repository. File pickers use the
desktop's XDG portal.

```sh
cargo run --locked
cargo run --locked -- ./README.md /absolute/path/config.toml
```

Opening the launcher shows the Library. File arguments open directly in an
editor. When Notes is running, a CLI or file-manager invocation sends its paths
to the primary process and opens a new window. Relative paths resolve in the
invoking shell. A new path is created on its first successful Save.

Install Knave and its companion apps with the [desktop installation guide](https://knave-de.github.io/introduction/getting-started/), or install components manually from their release archives.

### Release tarball

`knave-notepad-<tag>-linux-x86_64.tar.gz` ships a prebuilt `install.sh` and a
`BUILDINFO` file (`scripts/package-release.sh <tag>` builds both). Run
`./install.sh [--user | --system] [--uninstall]`; `--user` is the default and
nothing prompts except `sudo` for `--system` when needed. `--uninstall` removes
exactly the files an install of that mode writes and needs only `install.sh`
and `BUILDINFO`. Unknown flags exit with status 2.

`BUILDINFO` holds `key=value` lines in this order: `name`, `version`, `tag`,
`commit`, `knave_core` (the knave-de/knave tag or rev every `knave-*` git crate
resolves to, or `none`), `knave_ui`, `target`, `distro`, `distro_version`.
`scripts/check-release-package.sh` smoke-tests packaging, install and uninstall.

## Markdown

Library notes and markdown files (`.md`, `.markdown`, `.mdown`, `.mdwn`, `.mkd`,
`.mkdn`, `.mdx`) are formatted as you type. The text on disk is always exactly what
you typed.

- Symbols such as `#` and `**` are hidden, and appear again where the cursor or
  selection touches them. A heading shows its `#` from anywhere on its line; a code
  block shows its fences from anywhere inside it.
- Headings, bold, italic, strikethrough, inline code, code blocks, quotes, lists,
  checkboxes, links, and divider lines are drawn. Click a checkbox to toggle it.
- Ctrl+click opens a link. Web and mail links open in the desktop's default app;
  links to existing files open in Notes. Other kinds of link do not open.
- Tables are drawn with aligned columns, and symbols inside a cell appear while the
  cursor touches them. The `---` row under the header shows only while the cursor is
  on it. Images stay as source. JSX, imports, and exports in `.mdx` files are shown
  as code.
- The line number, word wrap, current-line, and visible whitespace settings apply as
  they do in plain text. With word wrap on, wide tables wrap inside their cells; with
  it off, long lines and tables scroll sideways.
- Tab and Library titles leave out the symbols too.
- **Show Markdown Source** in the **…** menu switches the current document to plain
  text, and **Render Markdown** switches it back.
- Documents over 1 MiB open as plain text to keep typing fast; the status bar says so.
  **Render Markdown** formats them anyway.

Other files open as plain text. `src/filetype.rs` maps filenames to document types.

## Code colors

Source files and fenced code blocks that name a language are colored with
[Tree-sitter](https://tree-sitter.github.io/). Text appears at once, and its colors
follow when a background thread has worked them out.

- Supported: Bash, C, C#, C++, CSS, diff, Go, HTML, Java, JavaScript, JSON, Lua,
  Makefile, PHP, Python, Ruby, Rust, TOML, TypeScript, TSX, XML, YAML, and Zig.
- Grammars are not shipped with Notes. The first time a language appears, Notes
  downloads its official WebAssembly grammar and color queries from GitHub, checks them
  against checksums built into Notes, and keeps them in
  `$XDG_CACHE_HOME/knave-notepad/grammars`. The status bar says so meanwhile.
- Turn off **Download syntax colors for new languages** in Settings to stay offline.
  Languages already downloaded keep their colors.
- Colors come from the Knave theme. `src/paint.rs` maps them in one place.
- Code over 1 MiB stays plain. Scripts and styles inside HTML are not colored.

`src/highlight/grammars.rs` lists each grammar with its version and checksums. After
changing it, check every language with real downloads:

```sh
cargo test --locked -- --ignored every_grammar
```

## Editing

- **New note** opens an empty managed draft. The first nonempty line becomes its
  title unless you rename it. Notes autosave to the Library.
- **Open File** opens a filesystem document. Ctrl+S saves its edits. The bookmark
  adds or removes the file's path in the Library. Close ends the current tab's
  view. Drag tabs to reorder them, or scroll the strip when tabs overflow.
- **Import as Note** creates an independent managed copy. **Export as File**
  writes an independent copy of a managed note.
- The editor renders visible lines directly through Knave UI display commands.
  It does not use a form text-input widget and has no 16 KiB document restriction.
- Text navigation includes grapheme-aware left/right/delete, word movement,
  Home/End, Ctrl+Home/End, Page Up/Down, and selection with Shift.
- Click/drag selects text; double-click selects a word; triple-click or the gutter
  selects a line. Shift-click extends selection. Both scrollbars can be dragged;
  Shift+wheel scrolls horizontally. Long lines scroll rather than wrap.
- Return splits lines and carries leading indentation when enabled. Tab inserts
  a literal tab or enough spaces to reach the next tab stop. With a selection,
  Tab indents complete lines; Shift+Tab removes one indentation level.
- The status bar reports save state, encoding, line endings, indentation,
  position, selection length, editing mode, and the current external file path.
- Find and Replace operate across the full document, including text outside the
  viewport. Searches are literal and case sensitive, and wrap at the document end.
- Direct editing preserves UTF-8 BOM, uniform LF/CRLF/CR line endings, and the
  presence of a trailing newline. Import normalizes line endings to LF.
- Save checks current bytes and file identity before replacing the target.
  Conflicts offer Reload from Disk, Overwrite, Save As, and Cancel. Save follows
  symlinks to their original target. Hard links and attributes the writer cannot
  preserve require saving to a new path.

**Settings** contains font size, Vim motions, absolute/relative line numbers,
spaces versus tabs, tab width (1–16), auto-indent, current-line highlighting, and
visible whitespace. Settings persist across restarts. Relative numbers show the
absolute line number on the cursor's line and distances on other lines.

| Shortcut | Action |
| --- | --- |
| Ctrl+T / Ctrl+N | New managed note |
| Ctrl+O | Open a filesystem file |
| Ctrl+W | Close the current tab |
| Ctrl+Tab / Ctrl+Shift+Tab | Next / previous document |
| Ctrl+Page Down / Ctrl+Page Up | Next / previous document |
| Ctrl+S | Save / retry a failed autosave |
| Ctrl+Shift+S | Export a managed note or Save As to a new path |
| Ctrl+F / Ctrl+H | Find / replace |
| Ctrl+A | Select all in plain editing |
| Ctrl+C / Ctrl+X / Ctrl+V | Plain editor clipboard |
| Ctrl+Z / Ctrl+Shift+Z or Ctrl+Y | Plain editor undo / redo |
| Ctrl++ / Ctrl+− / Ctrl+0 | Increase / decrease / reset font size |
| Insert | Toggle overwrite in plain editing |

## Vim motions

Modalkit owns modal state, motions, operators, registers, repeat, and undo.
Supported core editing includes Normal/Insert/Visual modes, counts, `hjkl`, word
and line motions, `gg`/`G`, operators such as `d`/`c`/`y`, `p`/`P`, `.`, and
`u`/Ctrl+R. Registers are shared across open tabs. App indentation and newline
policies participate in the same modal undo history.

Use `i` to insert and Escape to return to Normal mode. Yanks such as `yy`, `yw`,
and Visual `y` copy to the system clipboard when using the unnamed register.
Deletes, changes, and `p`/`P` use Vim's shared registers. Ctrl+Shift+C/X copy
or cut the selection, and Ctrl+Shift+V pastes from the system clipboard in
Insert mode. `/` and `?` open the app's literal search. Enter searches,
then `n`/`N` repeat. The command bar supports `:w`, `:q`, `:wq`, `:x`, `:e <path>`,
`:123` to jump to a line. `j` and `k` move by lines of the file; `gj` and `gk` move by
visible rows of a wrapped line. These `:set` options are available:

- `nu`/`nonu`, `rnu`/`nornu`
- `et`/`noet` (spaces/tabs)
- `ai`/`noai` (auto-indent)
- `ts=N` or `tabstop=N`

This is Vim-style editing, not a complete Vim implementation. Macro execution,
block-selection painting, regex search, and arbitrary Ex commands are not
implemented. Unsupported modalkit actions report a status message.

## Storage

The default locations follow the XDG base directories.

| Location | Contents |
| --- | --- |
| `~/.local/share/knave-notepad/notes/<uuid>.json` | One authoritative record per managed note |
| `~/.local/share/knave-notepad/library.json` | Note previews and metadata, external file references, and managed tab order |
| `~/.config/knave-notepad/settings.json` | Editor preferences |
| `~/.local/state/knave-notepad/recovery/<uuid>.json` | Checkpointed unsaved external edits |
| `~/.local/state/knave-notepad/session.json` | Clean shutdown marker |

Managed records can rebuild the note index. The first launch with a legacy
notebook migrates its notes and retains the original as
`notebook.json.migrated`. Back up both the `notes` directory and `library.json`
to retain the Library. Back up referenced files at their original paths.

External edits are checkpointed separately from the original file. After a
crash, Notes offers the available checkpoints for inspection. Saving recovered
content uses the same conflict checks as any other filesystem save.

## Development and verification

```sh
cargo fmt --all -- --check
cargo test --locked
cargo clippy --all-targets --locked -- -D warnings
cargo build --locked
```

Tests cover markdown parsing and layout, document navigation, Unicode graphemes, newlines/indentation,
selection and clipboard hooks, undo/redo, large documents, viewport rendering,
relative numbers, scrolling, tab order/lifecycle, modal history and registers,
commands, per-note storage, shared buffers, safe writes, conflict handling, and
crash recovery.

Two ignored tests check the markdown view with its real fonts and need a wgpu adapter
(software Vulkan works). Set `KNAVE_NOTEPAD_RENDER_DIR` to save the frames they draw:

```sh
cargo test --locked -- --ignored --nocapture render_tests
```

Notes runs on [knave-app](https://crates.io/crates/knave-app), which owns windows,
input, clipboard, IME, GPU rendering, and live theme updates; `src/app/host.rs`
connects it to the editor. Debug builds can write a rendered frame to a PNG for
visual checks through knave-app's `KNAVE_APP_CAPTURE_REQUEST`.
