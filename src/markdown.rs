//! Markdown structure, independent of layout. Offsets are UTF-8 bytes in the source text.
//!
//! The source is never rewritten. Each line records which bytes are syntax, and the
//! selection range that brings that syntax back while it is being edited.
pub use pulldown_cmark::Alignment;
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::ops::Range;

pub const BOLD: u8 = 1;
pub const ITALIC: u8 = 1 << 1;
pub const STRIKE: u8 = 1 << 2;
pub const CODE: u8 = 1 << 3;
pub const LINK: u8 = 1 << 4;
pub const MUTED: u8 = 1 << 5;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Kind {
    #[default]
    Text,
    Heading(u8),
    /// Fenced or indented code, HTML, MDX expressions, and front matter.
    Code,
    Table,
    /// The `| --- |` row, drawn as a border unless it is being edited.
    Delimiter,
    Rule,
}

/// What stands in for syntax while it is hidden.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Shown {
    Nothing,
    /// A bar at the marker; the marker's width is preserved.
    Quote,
    Bullet,
    Check {
        done: bool,
        /// The byte between the brackets.
        byte: usize,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Mark {
    pub range: Range<usize>,
    /// A selection touching this range, ends included, shows the source.
    pub reveal: Range<usize>,
    pub shown: Shown,
}

impl Mark {
    pub fn revealed(&self, selection: &Range<usize>) -> bool {
        selection.start <= self.reveal.end && selection.end >= self.reveal.start
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Line {
    pub kind: Kind,
    /// End of the indentation, quote, and list markers that wrapped rows align after.
    pub prefix: usize,
    pub marks: Vec<Mark>,
    pub spans: Vec<(Range<usize>, u8)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub rows: Range<usize>,
    pub alignments: Vec<Alignment>,
}

/// One table cell. Offsets are relative to the line.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Cell {
    /// Everything up to the next cell, with its bar and padding.
    pub raw: Range<usize>,
    pub body: Range<usize>,
}

/// A code block that names its language.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CodeBlock {
    pub language: String,
    /// The code, without fences or the markers of a surrounding quote or list.
    pub ranges: Vec<Range<usize>>,
}

/// The language from the text after an opening fence, such as `rust,ignore` or `{.python}`.
fn language(info: &str) -> String {
    info.trim_start_matches(['{', '.', ' '])
        .split([' ', '\t', ',', '{', '}', ':'])
        .next()
        .unwrap_or_default()
        .to_lowercase()
}

#[derive(Default)]
pub struct Analysis {
    pub lines: Vec<Line>,
    pub tables: Vec<Table>,
    pub links: Vec<(Range<usize>, String)>,
    pub code: Vec<CodeBlock>,
}

struct Rows<'a> {
    text: &'a str,
    starts: Vec<usize>,
}

impl Rows<'_> {
    fn at(&self, byte: usize) -> usize {
        self.starts.partition_point(|s| *s <= byte) - 1
    }
    fn end(&self, row: usize) -> usize {
        self.starts
            .get(row + 1)
            .map_or(self.text.len(), |next| next - 1)
    }
    /// Rows containing any byte of `range`.
    fn of(&self, range: &Range<usize>) -> Range<usize> {
        let first = self.at(range.start);
        first..self.at(range.end.saturating_sub(1).max(range.start)) + 1
    }
    /// The parts of `range` on each row, without line breaks.
    fn split(&self, range: &Range<usize>) -> impl Iterator<Item = (usize, Range<usize>)> {
        self.of(range).filter_map(|row| {
            let part = range.start.max(self.starts[row])..range.end.min(self.end(row));
            (part.start < part.end).then_some((row, part))
        })
    }
}

struct Open {
    style: u8,
    range: Range<usize>,
    content: Option<Range<usize>>,
    link: Option<String>,
}

#[derive(Clone, Default)]
struct RowInfo {
    quotes: usize,
    items: Vec<usize>,
    task: Option<(Range<usize>, bool)>,
}

fn hide(range: Range<usize>, reveal: Range<usize>) -> Mark {
    Mark {
        range,
        reveal,
        shown: Shown::Nothing,
    }
}

/// Markdown blocks that MDX defines as JavaScript or JSX.
fn mdx_code(text: &str) -> bool {
    let next = text.chars().nth(1).unwrap_or(' ');
    text.starts_with("import ")
        || text.starts_with("export ")
        || text.starts_with('{')
        || (text.starts_with('<') && (next.is_uppercase() || matches!(next, '/' | '>')))
}

pub fn parse(text: &str, mdx: bool) -> Analysis {
    let rows = Rows {
        text,
        starts: std::iter::once(0)
            .chain(text.match_indices('\n').map(|(i, _)| i + 1))
            .collect(),
    };
    let count = rows.starts.len();
    let mut lines = vec![Line::default(); count];
    let mut info = vec![RowInfo::default(); count];
    let mut links: Vec<(Range<usize>, String)> = Vec::new();
    let mut tables = Vec::new();
    let mut code: Vec<CodeBlock> = Vec::new();
    let mut in_code = false;
    let mut open: Vec<Open> = Vec::new();
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS;

    for (event, range) in Parser::new_ext(text, options).into_offset_iter() {
        // Inline syntax is whatever an element covers beyond its children.
        if !matches!(event, Event::End(_))
            && let Some(parent) = open.last_mut()
        {
            parent.content = Some(match parent.content.take() {
                Some(content) => content.start.min(range.start)..content.end.max(range.end),
                None => range.clone(),
            });
        }
        let block = |lines: &mut Vec<Line>, kind| {
            for row in rows.of(&range) {
                lines[row].kind = kind;
            }
        };
        match event {
            Event::Start(tag) => {
                let mut link = None;
                let style = match tag {
                    Tag::Heading { level, .. } => {
                        let setext = !text[range.clone()].trim_start().starts_with('#');
                        let end = range.start + text[range.clone()].trim_end().len();
                        // `text` over a lone `-` is a list being typed, not a heading.
                        let underline = rows.starts[rows.at(end)];
                        if setext && text[underline..end].trim() == "-" {
                            continue;
                        }
                        let level = match level {
                            HeadingLevel::H1 => 1,
                            HeadingLevel::H2 => 2,
                            HeadingLevel::H3 => 3,
                            HeadingLevel::H4 => 4,
                            HeadingLevel::H5 => 5,
                            HeadingLevel::H6 => 6,
                        };
                        let covered = rows.of(&(range.start..end));
                        for row in covered.clone() {
                            lines[row].kind = Kind::Heading(level);
                        }
                        if setext {
                            let row = covered.end - 1;
                            lines[row].kind = Kind::Text;
                            lines[row].spans.push((underline..end, MUTED));
                        }
                        0
                    }
                    Tag::Paragraph if mdx && mdx_code(&text[range.clone()]) => {
                        block(&mut lines, Kind::Code);
                        continue;
                    }
                    Tag::BlockQuote(_) => {
                        for row in rows.of(&range) {
                            info[row].quotes += 1;
                        }
                        continue;
                    }
                    Tag::Item => {
                        info[rows.at(range.start)].items.push(range.start);
                        continue;
                    }
                    Tag::CodeBlock(kind) => {
                        block(&mut lines, Kind::Code);
                        if let CodeBlockKind::Fenced(info) = kind {
                            fences(&rows, &mut lines, &range);
                            code.push(CodeBlock {
                                language: language(&info),
                                ranges: Vec::new(),
                            });
                            in_code = true;
                        }
                        continue;
                    }
                    Tag::HtmlBlock => {
                        block(&mut lines, Kind::Code);
                        continue;
                    }
                    Tag::MetadataBlock(_) => {
                        block(&mut lines, Kind::Code);
                        code.push(CodeBlock {
                            language: "yaml".into(),
                            ranges: Vec::new(),
                        });
                        in_code = true;
                        continue;
                    }
                    Tag::Table(alignments) => {
                        block(&mut lines, Kind::Table);
                        let rows = rows.of(&range);
                        if rows.len() > 1 {
                            lines[rows.start + 1].kind = Kind::Delimiter;
                        }
                        tables.push(Table { rows, alignments });
                        continue;
                    }
                    Tag::TableHead => {
                        for (row, part) in rows.split(&range) {
                            lines[row].spans.push((part, BOLD));
                        }
                        continue;
                    }
                    Tag::Emphasis => ITALIC,
                    Tag::Strong => BOLD,
                    Tag::Strikethrough => STRIKE,
                    Tag::Link { dest_url, .. } => {
                        link = Some(dest_url.into_string());
                        LINK
                    }
                    // An image stays as its source until inline images are supported.
                    Tag::Image { dest_url, .. } => {
                        links.push((range.clone(), dest_url.into_string()));
                        for (row, part) in rows.split(&range) {
                            lines[row].spans.push((part, LINK));
                        }
                        continue;
                    }
                    _ => continue,
                };
                open.push(Open {
                    style,
                    range,
                    content: None,
                    link,
                });
            }
            Event::End(
                TagEnd::Heading(_)
                | TagEnd::Emphasis
                | TagEnd::Strong
                | TagEnd::Strikethrough
                | TagEnd::Link,
            ) => {
                // A skipped heading has no entry of its own.
                let Some(index) = open.iter().rposition(|entry| entry.range == range) else {
                    continue;
                };
                let entry = open.remove(index);
                close(&rows, &mut lines, &mut links, entry);
            }
            Event::Code(_) => {
                let source = &text[range.clone()];
                let ticks = source.len() - source.trim_start_matches('`').len();
                for (row, part) in rows.split(&range) {
                    lines[row].spans.push((part, CODE));
                }
                for part in [
                    range.start..range.start + ticks,
                    range.end - ticks..range.end,
                ] {
                    lines[rows.at(part.start)]
                        .marks
                        .push(hide(part, range.clone()));
                }
            }
            Event::Text(_) if in_code => {
                if let Some(block) = code.last_mut() {
                    block.ranges.push(range);
                }
            }
            Event::End(TagEnd::CodeBlock | TagEnd::MetadataBlock(_)) => in_code = false,
            Event::InlineHtml(_) => {
                for (row, part) in rows.split(&range) {
                    lines[row].spans.push((part, MUTED));
                }
            }
            Event::Rule => {
                let row = rows.at(range.start);
                let end = rows.end(row);
                lines[row].kind = Kind::Rule;
                lines[row]
                    .marks
                    .push(hide(range.start..end, rows.starts[row]..end));
            }
            Event::TaskListMarker(done) => {
                let row = rows.at(range.start);
                info[row].task = Some((range, done));
            }
            _ => {}
        }
    }

    for (row, line) in lines.iter_mut().enumerate() {
        let end = rows.end(row);
        if matches!(line.kind, Kind::Text | Kind::Heading(_) | Kind::Table) {
            bare_links(&rows, row, line, &mut links);
        }
        prefix(text, rows.starts[row]..end, &info[row], line);
    }
    links.sort_by_key(|(range, _)| range.start);
    Analysis {
        lines,
        tables,
        links,
        code,
    }
}

fn close(rows: &Rows, lines: &mut [Line], links: &mut Vec<(Range<usize>, String)>, entry: Open) {
    let Open {
        style,
        range,
        content,
        link,
    } = entry;
    let heading = style == 0;
    if let Some(url) = link {
        links.push((range.clone(), url));
    }
    if !heading {
        for (row, part) in rows.split(&range) {
            lines[row].spans.push((part, style));
        }
    }
    // Hiding an element with nothing inside would make it disappear.
    let Some(content) = content.filter(|content| !content.is_empty()) else {
        return;
    };
    if heading && !rows.text[range.clone()].starts_with('#') {
        return;
    }
    let end = range.start + rows.text[range.clone()].trim_end_matches('\n').len();
    for side in [range.start..content.start, content.end..end] {
        for (row, part) in rows.split(&side) {
            let reveal = if heading {
                rows.starts[row]..rows.end(row)
            } else {
                range.clone()
            };
            lines[row].marks.push(hide(part, reveal));
        }
    }
}

fn fences(rows: &Rows, lines: &mut [Line], range: &Range<usize>) {
    let covered = rows.of(range);
    let reveal = range.start..rows.end(covered.end - 1);
    let fence = |row: usize| {
        let start = rows.starts[row].max(range.start);
        let line = &rows.text[start..rows.end(row)];
        // A closing fence can sit inside a quote.
        let body = line.trim_start_matches([' ', '\t', '>']);
        let symbol = body.chars().next().filter(|c| matches!(c, '`' | '~'))?;
        let length = body.len() - body.trim_start_matches(symbol).len();
        let start = start + line.len() - body.len();
        (length >= 3).then(|| (start..start + length, body[length..].trim().is_empty()))
    };
    let Some((opening, _)) = fence(covered.start) else {
        return;
    };
    let last = covered.end - 1;
    if last > covered.start
        && let Some((closing, true)) = fence(last)
        && closing.len() >= opening.len()
    {
        lines[last].marks.push(hide(closing, reveal.clone()));
    }
    let row = covered.start;
    let info = opening.end..rows.end(row);
    if !info.is_empty() {
        lines[row].spans.push((info, MUTED));
    }
    lines[row].marks.push(hide(opening, reveal));
}

/// Plain `https://` addresses, which CommonMark leaves as text.
fn bare_links(rows: &Rows, row: usize, line: &mut Line, links: &mut Vec<(Range<usize>, String)>) {
    let base = rows.starts[row];
    let source = &rows.text[base..rows.end(row)];
    let mut from = 0;
    while let Some(found) = source[from..].find("http") {
        let start = from + found;
        let rest = &source[start..];
        from = start + 4;
        let Some(scheme) = ["https://", "http://"]
            .into_iter()
            .find(|scheme| rest.starts_with(scheme))
        else {
            continue;
        };
        let length = rest
            .find(|c: char| {
                c.is_whitespace()
                    || matches!(c, '<' | '>' | '"' | '`')
                    || (c == '|' && line.kind == Kind::Table)
            })
            .unwrap_or(rest.len());
        let mut url = rest[..length].trim_end_matches(['.', ',', ';', ':', '!', '?', '\'', '*']);
        // Drop a bracket opened before the address, as in `(see https://example.com)`.
        while url.ends_with(')') && url.matches(')').count() > url.matches('(').count() {
            url = &url[..url.len() - 1];
        }
        let range = base + start..base + start + url.len();
        let taken = line
            .spans
            .iter()
            .any(|(span, style)| style & (LINK | CODE) != 0 && overlap(span, &range));
        if url.len() > scheme.len() && !taken {
            // Underscores and asterisks inside an address are not emphasis.
            line.marks.retain(|mark| !overlap(&mark.range, &range));
            line.spans.push((range.clone(), LINK));
            from = range.end - base;
            links.push((range, url.to_owned()));
        }
    }
}

fn overlap(a: &Range<usize>, b: &Range<usize>) -> bool {
    a.start < b.end && b.start < a.end
}

fn prefix(text: &str, range: Range<usize>, info: &RowInfo, line: &mut Line) {
    let spaces = |from: usize| {
        let rest = &text[from..range.end];
        from + rest.len() - rest.trim_start_matches([' ', '\t']).len()
    };
    let mut position = range.start;
    let mut quotes = info.quotes;
    loop {
        let next = spaces(position);
        if quotes > 0 && text[next..range.end].starts_with('>') {
            quotes -= 1;
            line.marks.push(Mark {
                range: next..next + 1,
                reveal: range.clone(),
                shown: Shown::Quote,
            });
            position = next + 1;
            if text[position..range.end].starts_with(' ') {
                position += 1;
            }
            continue;
        }
        if info.items.contains(&next) {
            let digits = text[next..range.end]
                .bytes()
                .take_while(u8::is_ascii_digit)
                .count();
            let marker = next + digits + 1;
            let mut content = spaces(marker);
            // Five or more spaces after a marker start indented code.
            if content - marker > 4 {
                content = marker + 1;
            }
            let task = info.task.as_ref().filter(|(task, _)| task.start == content);
            if let Some((task, done)) = task {
                line.marks.push(Mark {
                    range: next..task.end,
                    reveal: next..task.end - 1,
                    shown: Shown::Check {
                        done: *done,
                        byte: task.start + 1,
                    },
                });
                position = (task.end + 1).min(range.end);
                if *done {
                    line.spans.push((position..range.end, STRIKE | MUTED));
                }
            } else {
                if digits == 0 && content > marker {
                    line.marks.push(Mark {
                        range: next..marker,
                        reveal: next..content - 1,
                        shown: Shown::Bullet,
                    });
                }
                position = content;
            }
            continue;
        }
        if matches!(line.kind, Kind::Text | Kind::Heading(_)) {
            position = next;
        }
        break;
    }
    line.prefix = position;
}

/// Split a table row at its unescaped bars. Extra cells are kept, unlike in HTML output.
pub fn cells(source: &str, from: usize) -> Vec<Cell> {
    let blank = |c: char| matches!(c, ' ' | '\t');
    let end = source.len();
    let trim = |range: Range<usize>| {
        let text = &source[range.clone()];
        let start = range.start + text.len() - text.trim_start_matches(blank).len();
        if start == range.end {
            // Leave one space of padding before text typed into an empty cell.
            let middle = (range.start + 1).min(range.end);
            return middle..middle;
        }
        start..start + text.trim_matches(blank).len()
    };
    let bytes = source.as_bytes();
    let bars = (from..end).filter(|&at| {
        let escapes = bytes[from..at].iter().rev().take_while(|b| **b == b'\\');
        bytes[at] == b'|' && escapes.count() % 2 == 0
    });
    let mut cells: Vec<Cell> = Vec::new();
    let (mut raw, mut body) = (from, from);
    for bar in bars {
        if cells.is_empty() && raw == body && source[from..bar].chars().all(blank) {
            body = bar + 1;
            continue;
        }
        cells.push(Cell {
            raw: raw..bar + 1,
            body: trim(body..bar),
        });
        (raw, body) = (bar + 1, bar + 1);
    }
    match cells.last_mut() {
        Some(last) if source[body..].chars().all(blank) => last.raw.end = end,
        _ => cells.push(Cell {
            raw: raw..end,
            body: trim(body..end),
        }),
    }
    cells
}

/// The first line with visible text, as the markdown view draws it.
pub fn title(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .take(20)
        .find_map(|source| {
            let analysis = parse(source, false);
            let line = &analysis.lines[0];
            if line.kind == Kind::Code {
                return None;
            }
            let shown: String = source
                .char_indices()
                .filter(|(at, _)| !line.marks.iter().any(|mark| mark.range.contains(at)))
                .map(|(_, c)| c)
                .collect();
            let shown = shown.trim();
            (!shown.is_empty() && shown.contains(|c| c != '#')).then(|| shown.to_owned())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Source with hidden syntax removed and stand-ins drawn, for a cursor far away.
    fn shown(text: &str) -> Vec<String> {
        shown_at(text, usize::MAX..usize::MAX, false)
    }
    fn shown_at(text: &str, selection: Range<usize>, mdx: bool) -> Vec<String> {
        let analysis = parse(text, mdx);
        let mut start = 0;
        text.split('\n')
            .zip(&analysis.lines)
            .map(|(source, line)| {
                let mut result = String::new();
                for (i, c) in source.char_indices() {
                    let byte = start + i;
                    match line
                        .marks
                        .iter()
                        .find(|m| m.range.contains(&byte) && !m.revealed(&selection))
                    {
                        Some(mark) if mark.range.start == byte => {
                            result.push_str(match mark.shown {
                                Shown::Nothing => "",
                                Shown::Quote => "|",
                                Shown::Bullet => "•",
                                Shown::Check { done: true, .. } => "☑",
                                Shown::Check { done: false, .. } => "☐",
                            })
                        }
                        Some(_) => {}
                        None => result.push(c),
                    }
                }
                start += source.len() + 1;
                result
            })
            .collect()
    }
    fn styles(text: &str) -> Vec<(&str, u8)> {
        parse(text, false)
            .lines
            .iter()
            .flat_map(|line| line.spans.clone())
            .map(|(range, style)| (&text[range], style))
            .collect()
    }

    #[test]
    fn inline_syntax_is_hidden_and_styled() {
        assert_eq!(
            shown("Buy **oat** *or* ***soy*** `milk` ~~now~~ [here](https://a.b)"),
            ["Buy oat or soy milk now here"]
        );
        assert_eq!(
            styles("**a** *b* ~~c~~ `d` [e](f)"),
            [
                ("**a**", BOLD),
                ("*b*", ITALIC),
                ("~~c~~", STRIKE),
                ("`d`", CODE),
                ("[e](f)", LINK)
            ]
        );
    }

    #[test]
    fn only_the_touched_element_shows_its_syntax() {
        let text = "a **b** and **c**";
        for cursor in [2, 4, 7] {
            assert_eq!(
                shown_at(text, cursor..cursor, false),
                ["a **b** and c"],
                "cursor {cursor}"
            );
        }
        assert_eq!(shown_at(text, 9..9, false), ["a b and c"]);
        assert_eq!(shown_at(text, 0..text.len(), false), [text]);
        assert_eq!(shown_at("# Title\nx", 5..5, false), ["# Title", "x"]);
        assert_eq!(shown_at("# Title\nx", 8..8, false), ["Title", "x"]);
    }

    #[test]
    fn headings_cover_atx_setext_and_text_being_typed() {
        let analysis = parse("# One\n###### Six ##\nTwo\n===\n#tag", false);
        let kinds: Vec<_> = analysis.lines.iter().map(|line| line.kind).collect();
        assert_eq!(
            kinds,
            [
                Kind::Heading(1),
                Kind::Heading(6),
                Kind::Heading(1),
                Kind::Text,
                Kind::Text
            ]
        );
        assert_eq!(shown("###### Six ##"), ["Six"]);
        assert_eq!(shown("# "), ["# "]);
        assert_eq!(parse("Shopping\n-", false).lines[0].kind, Kind::Text);
        assert_eq!(
            parse("Shopping\n---", false).lines[0].kind,
            Kind::Heading(2)
        );
    }

    #[test]
    fn lists_tasks_and_quotes_replace_their_markers() {
        assert_eq!(
            shown("- one\n  - two\n1. three\n- [ ] todo\n- [x] done\n> said\n> - both\n-"),
            [
                "• one",
                "  • two",
                "1. three",
                "☐ todo",
                "☑ done",
                "| said",
                "| • both",
                "-"
            ]
        );
        let text = "> - [x] done";
        let line = &parse(text, false).lines[0];
        assert_eq!(&text[line.prefix..], "done");
        assert!(line.marks.iter().any(|mark| {
            mark.shown
                == Shown::Check {
                    done: true,
                    byte: 5,
                }
        }));
        // Typing after a bullet keeps it drawn; touching the marker shows the source.
        assert_eq!(shown_at("- one", 2..2, false), ["• one"]);
        assert_eq!(shown_at("- one", 0..0, false), ["- one"]);
    }

    #[test]
    fn code_blocks_hide_fences_until_the_cursor_enters() {
        let text = "```rust\nlet a = *b*;\n```\nafter";
        assert_eq!(shown(text), ["rust", "let a = *b*;", "", "after"]);
        assert_eq!(
            shown_at(text, 10..10, false),
            ["```rust", "let a = *b*;", "```", "after"]
        );
        let kinds: Vec<_> = parse(text, false).lines.iter().map(|l| l.kind).collect();
        assert_eq!(kinds, [Kind::Code, Kind::Code, Kind::Code, Kind::Text]);
        assert_eq!(shown("> ```\n> a\n> ```"), ["| ", "| a", "| "]);
        // An unfinished block keeps its last code line.
        assert_eq!(shown("```\ncode"), ["", "code"]);
        assert_eq!(shown("```"), [""]);
        // Indentation belongs to the code.
        assert_eq!(parse("```\n    x\n```", false).lines[1].prefix, 4);
    }

    #[test]
    fn tables_split_into_cells_that_cover_the_whole_row() {
        let table = "| **a** | b |\n| --- | :-: |\n| `c` | d |\nafter";
        let analysis = parse(table, false);
        let kinds: Vec<_> = analysis.lines.iter().map(|line| line.kind).collect();
        assert_eq!(kinds[..3], [Kind::Table, Kind::Delimiter, Kind::Table]);
        assert_eq!(
            analysis.tables[0].alignments,
            [Alignment::None, Alignment::Center]
        );
        assert_eq!(shown(table)[0], "| a | b |");
        for (row, bodies) in [
            ("| a | b c |", vec!["a", "b c"]),
            ("a | b", vec!["a", "b"]),
            ("|a||", vec!["a", ""]),
            ("| a \\| b | c |  ", vec!["a \\| b", "c"]),
            ("| é | 界 | extra", vec!["é", "界", "extra"]),
            ("|", vec![""]),
            ("|  |", vec![""]),
        ] {
            let cells = cells(row, 0);
            let found: Vec<_> = cells.iter().map(|cell| &row[cell.body.clone()]).collect();
            assert_eq!(found, bodies, "{row}");
            assert_eq!(
                (cells[0].raw.start, cells.last().unwrap().raw.end),
                (0, row.len())
            );
            for pair in cells.windows(2) {
                assert_eq!(pair[0].raw.end, pair[1].raw.start);
            }
            for cell in &cells {
                assert!(cell.raw.start <= cell.body.start && cell.body.end <= cell.raw.end);
            }
        }
    }

    #[test]
    fn titles_read_like_the_drawn_first_line() {
        for (text, expected) in [
            ("# Research *Statement*\nx", Some("Research Statement")),
            ("\n\n- [ ] **buy** [milk](https://a.b)", Some("buy milk")),
            ("---\n## After a rule", Some("After a rule")),
            ("1. First", Some("1. First")),
            ("plain # text", Some("plain # text")),
            ("#", None),
            ("", None),
        ] {
            assert_eq!(title(text).as_deref(), expected, "{text}");
        }
        // Titles saved by earlier versions are converted when shown.
        assert_eq!(title(&title("# A `b`").unwrap()).unwrap(), "A b");
    }

    #[test]
    fn images_and_rules_are_recognized() {
        assert_eq!(shown("![alt](a.png)"), ["![alt](a.png)"]);
        assert_eq!(parse("a\n\n---", false).lines[2].kind, Kind::Rule);
    }

    #[test]
    fn links_include_bare_addresses_without_punctuation() {
        let targets = |text| {
            parse(text, false)
                .links
                .into_iter()
                .map(|(_, url)| url)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            targets("[a](b.md) <https://c.d> (see https://e.f/g_h_i(j)). `https://no`"),
            ["b.md", "https://c.d", "https://e.f/g_h_i(j)"]
        );
        assert_eq!(targets("https:// http"), Vec::<String>::new());
        assert_eq!(shown("https://a.b/_c_"), ["https://a.b/_c_"]);
        assert_eq!(shown("[](empty)"), ["[](empty)"]);
    }

    #[test]
    fn mdx_code_is_not_formatted() {
        let text = "import A from './a_b_c'\n\n<Card title={x}>\n\n**bold**\n\n</Card>";
        let kinds: Vec<_> = parse(text, true).lines.iter().map(|l| l.kind).collect();
        assert_eq!(kinds[0], Kind::Code);
        assert_eq!(kinds[2], Kind::Code);
        assert_eq!(kinds[4], Kind::Text);
        assert_eq!(kinds[6], Kind::Code);
        assert_eq!(parse(text, false).lines[0].kind, Kind::Text);
    }

    #[test]
    fn every_line_and_mark_stays_inside_its_own_line() {
        let source = "# é **ü**\r\n> - [ ] *a\n> b* `c\nd`\n\n~~~x\n>\n~~~\n1) z\n\t- y\n---\na: b\n---\n\
                      | a |\n|---|\n**[x\ny](z)**\n<b>\n&amp; \\* [r]\n\n[r]: /u\n     - q\n*";
        // Every prefix is a document the user passes through while typing.
        for (end, _) in source.char_indices().chain([(source.len(), ' ')]) {
            let text = &source[..end];
            let analysis = parse(text, false);
            let lines: Vec<_> = text.split('\n').collect();
            assert_eq!(analysis.lines.len(), lines.len());
            let mut start = 0;
            for (source, line) in lines.iter().zip(&analysis.lines) {
                let bounds = start..=start + source.len();
                assert!(bounds.contains(&line.prefix) && text.is_char_boundary(line.prefix));
                for range in line
                    .marks
                    .iter()
                    .map(|mark| &mark.range)
                    .chain(line.spans.iter().map(|(range, _)| range))
                {
                    assert!(bounds.contains(&range.start) && bounds.contains(&range.end));
                    assert!(range.start <= range.end);
                    assert!(text.is_char_boundary(range.start) && text.is_char_boundary(range.end));
                }
                start += source.len() + 1;
            }
        }
    }

    #[test]
    fn code_blocks_name_their_language_and_skip_markers() {
        let text = "---\na: 1\n---\n\n```rust,ignore\nfn\n```\n\n> - ~~~ {.Python}\n>   x\n>\n>   y\n>   ~~~\n\n```\nplain\n```\n\n    indented\n";
        let code: Vec<(String, String)> = parse(text, false)
            .code
            .into_iter()
            .map(|block| {
                let joined = block.ranges.iter().map(|range| &text[range.clone()]);
                (block.language, joined.collect())
            })
            .collect();
        let expected = [
            ("yaml", "a: 1\n"),
            ("rust", "fn\n"),
            ("python", "x\n\ny\n"),
            ("", "plain\n"),
        ];
        assert_eq!(
            code,
            expected.map(|(language, code)| (language.into(), code.into()))
        );
    }
}
