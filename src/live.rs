//! Live markdown layout. Source bytes map to measured, styled text whose syntax appears
//! only where the selection touches it.
//!
//! Lines have individual heights, so the scroll position is a source line plus a pixel
//! offset into it. Only lines near the viewport are measured; the others use estimates.
use crate::{
    editor::Document,
    highlight::{self, Block as Code, Span},
    markdown::{self, Alignment, Analysis, Kind, Line, Shown},
    paint::{Palette, contains, rect},
    store::Settings,
};
use knave_ui::toolkit::{Caret, TextMeasurer};
use knave_ui::{
    Border, Color, CornerRadii, DisplayCommand, FontStyle, ImageStyle, Rect, ShapePaint, TextAlign,
    TextSpan, TextStyle, TextWrap, Transform2D, UiImage,
};
use std::{collections::HashMap, ops::Range};
use unicode_segmentation::UnicodeSegmentation;

/// Space between text and the gutter or window edge.
const SIDE: f32 = 16.0;
/// Space inside table cells.
const CELL: [f32; 2] = [10.0, 5.0];
/// Rows measured for a table's column widths. Text in later rows wraps to fit.
const TABLE_ROWS: usize = 500;
/// Unwrapped pieces are shorter, because the renderer also limits how wide text can be.
const UNWRAPPED_PIECE: usize = 256;
const TOP: f32 = 20.0;
const BOTTOM: f32 = 60.0;
const CODE_PAD: f32 = 8.0;
/// Space kept between the cursor and the viewport edge.
const MARGIN: f32 = 8.0;
/// Longer lines are laid out in pieces, so one line cannot exceed the renderer's limits.
const PIECE: usize = 4096;
/// Lines beyond the viewport that keep their measured text.
const KEEP: usize = 200;

/// Everything besides the document that affects layout.
#[derive(Clone, Copy)]
pub struct Env<'a> {
    pub id: &'a str,
    pub mdx: bool,
    pub area: Rect,
    pub settings: &'a Settings,
    pub colors: &'a [Span],
    pub palette: Palette,
    /// Keep syntax as it is while a pointer selection is in progress.
    pub frozen: bool,
}

/// A run of display text and the source it came from, relative to the line.
#[derive(Clone, Debug, PartialEq)]
struct Segment {
    display: Range<usize>,
    source: Range<usize>,
    /// Bytes correspond one to one. Otherwise the text stands in for syntax.
    exact: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Decoration {
    Code,
    Underline,
    Strike,
}

/// Where a table cell sits, relative to the table.
#[derive(Clone, Debug, PartialEq)]
struct CellBox {
    left: f32,
    width: f32,
    raw: Range<usize>,
    body: Range<usize>,
    alignment: Alignment,
}

/// How a line's blocks are arranged.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Flow {
    /// Wrapped pieces, one below the other.
    Stack,
    /// Unwrapped pieces, side by side.
    Line,
    /// Table cells.
    Cells,
}

/// One text block: its input, before measuring.
#[derive(Clone, Debug, PartialEq)]
struct Text {
    /// Source offset within the line where this block begins.
    source: usize,
    width: f32,
    style: TextStyle,
    spans: Vec<TextSpan>,
    segments: Vec<Segment>,
    decorations: Vec<(Range<usize>, Decoration)>,
    cell: Option<CellBox>,
}

impl Text {
    fn new(source: usize, width: f32, style: TextStyle) -> Self {
        Self {
            source,
            width,
            style,
            spans: Vec::new(),
            segments: Vec::new(),
            decorations: Vec::new(),
            cell: None,
        }
    }
    /// Where the cursor goes when nothing is drawn.
    fn empty(&self) -> usize {
        self.cell
            .as_ref()
            .map_or(self.source, |cell| cell.body.start)
    }
    fn len(&self) -> usize {
        self.segments.last().map_or(0, |last| last.display.end)
    }
    fn push(&mut self, text: &str, source: Range<usize>, exact: bool, span: TextSpan) {
        let start = self.len();
        self.segments.push(Segment {
            display: start..start + text.len(),
            source,
            exact,
        });
        if let Some(last) = self.spans.last_mut() {
            let same = TextSpan {
                text: String::new(),
                ..last.clone()
            } == span;
            if same {
                last.text.push_str(text);
                return;
            }
        }
        self.spans.push(TextSpan {
            text: text.to_owned(),
            ..span
        });
    }
    fn display(&self, source: usize) -> usize {
        for segment in &self.segments {
            if source <= segment.source.start {
                return segment.display.start;
            }
            if source < segment.source.end {
                return if segment.exact {
                    segment.display.start + source - segment.source.start
                } else {
                    segment.display.start
                };
            }
        }
        self.len()
    }
    /// A boundary between visible runs belongs to the text before it.
    fn source(&self, display: usize) -> usize {
        for (index, segment) in self.segments.iter().enumerate() {
            if display > segment.display.end || (display == segment.display.start && index > 0) {
                continue;
            }
            let offset = display - segment.display.start;
            return if segment.exact {
                segment.source.start + offset
            } else if offset * 2 < segment.display.len() {
                segment.source.start
            } else {
                segment.source.end
            };
        }
        self.segments
            .last()
            .map_or(self.empty(), |last| last.source.end)
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Check {
    display: usize,
    done: bool,
    /// Offset of the byte between the brackets, within the line.
    byte: usize,
}

/// The borders of one table row.
#[derive(Clone, Debug, PartialEq)]
struct Grid {
    edges: Vec<f32>,
    header: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct Spec {
    before: f32,
    after: f32,
    /// Background above the first and below the last line of a code block.
    pad: [f32; 2],
    code: bool,
    rule: bool,
    flow: Flow,
    grid: Option<Grid>,
    prefix: Option<Text>,
    content: Vec<Text>,
    quotes: Vec<usize>,
    check: Option<Check>,
}

/// A visual row of wrapped text.
#[derive(Clone, Debug)]
struct Row {
    y: f32,
    height: f32,
    carets: Range<usize>,
    end: usize,
    end_x: f32,
}

#[derive(Clone, Debug)]
struct Block {
    text: Text,
    x: f32,
    y: f32,
    height: f32,
    carets: Vec<Caret>,
    rows: Vec<Row>,
}

impl Block {
    fn measure(text: Text, x: f32, y: f32, measure: &mut dyn TextMeasurer) -> Self {
        let layout = if text.spans.is_empty() {
            Default::default()
        } else {
            measure.measure_spans(&text.spans, &text.style, text.width)
        };
        let mut carets = layout.carets;
        if carets.is_empty() {
            carets.push(Caret {
                height: text.style.line_height,
                ..Default::default()
            });
        }
        let length = text.len();
        let mut rows = Vec::new();
        let mut first = 0;
        for index in 0..carets.len() {
            let next = carets.get(index + 1).copied();
            if next.is_some_and(|next| next.y <= carets[index].y) {
                continue;
            }
            let caret = carets[index];
            let mut row = Row {
                y: caret.y,
                height: caret.height,
                carets: first..index + 1,
                end: next.map_or(length, |next| next.byte),
                end_x: caret.x,
            };
            first = index + 1;
            // The renderer reports one caret per byte, at the end of the earlier row. A
            // cursor before the first character of a wrapped row belongs on that row.
            if let Some(next) = next
                && next.x > 0.01
                && row.carets.len() > 1
            {
                row.end = caret.byte;
                row.carets.end = index;
                first = index;
                carets[index] = Caret {
                    x: 0.0,
                    y: next.y,
                    height: next.height,
                    ..caret
                };
            }
            rows.push(row);
        }
        Self {
            height: layout.size[1].max(text.style.line_height),
            text,
            x,
            y,
            carets,
            rows,
        }
    }
    fn caret(&self, display: usize) -> Caret {
        let index = self.carets.partition_point(|caret| caret.byte <= display);
        self.carets[index.saturating_sub(1)]
    }
    fn row_of(&self, display: usize) -> usize {
        let index = self.carets.partition_point(|caret| caret.byte <= display);
        let index = index.saturating_sub(1);
        self.rows
            .partition_point(|row| row.carets.end <= index)
            .min(self.rows.len() - 1)
    }
    fn end_x(&self) -> f32 {
        self.rows.last().map_or(0.0, |row| row.end_x)
    }
    /// The source offset nearest `x` on one row.
    fn hit(&self, row: usize, x: f32) -> usize {
        let nearest = self.carets[self.rows[row].carets.clone()]
            .iter()
            .min_by(|a, b| (a.x - x).abs().total_cmp(&(b.x - x).abs()))
            .map_or(0, |caret| caret.byte);
        self.text.source(nearest)
    }
    /// One rectangle per row covered by a display range, relative to the block.
    fn rects(&self, range: Range<usize>) -> Vec<Rect> {
        self.rows
            .iter()
            .filter_map(|row| {
                let first = self.carets[row.carets.start].byte;
                let (start, end) = (range.start.max(first), range.end.min(row.end));
                if start >= end {
                    return None;
                }
                let from = self.caret(start).x;
                let to = if end == row.end {
                    row.end_x
                } else {
                    self.caret(end).x
                };
                let x = from.min(to);
                Some(Rect::new(x, row.y, (to - from).abs(), row.height))
            })
            .collect()
    }
}

struct Laid {
    spec: Spec,
    prefix: Option<Block>,
    content: Vec<Block>,
    /// Where content begins, after the prefix.
    origin: f32,
    width: f32,
    height: f32,
}

impl Laid {
    fn new(spec: Spec, measure: &mut dyn TextMeasurer) -> Self {
        let prefix = spec
            .prefix
            .clone()
            .map(|text| Block::measure(text, 0.0, spec.before, measure));
        let origin = prefix.as_ref().map_or(0.0, Block::end_x);
        let (mut x, mut y) = (origin, spec.before);
        let mut bottom = prefix
            .as_ref()
            .map_or(spec.before, |block| block.y + block.height);
        let mut content = Vec::with_capacity(spec.content.len());
        for text in &spec.content {
            let mut text = text.clone();
            let block = match (spec.flow, text.cell.clone()) {
                (Flow::Cells, Some(cell)) => {
                    let left = origin + cell.left + CELL[0];
                    let mut block = Block::measure(text, left, y + CELL[1], measure);
                    let free = (cell.width - CELL[0] * 2.0 - block.end_x()).max(0.0);
                    if block.rows.len() == 1 {
                        block.x += match cell.alignment {
                            Alignment::Center => free / 2.0,
                            Alignment::Right => free,
                            Alignment::None | Alignment::Left => 0.0,
                        };
                    }
                    bottom = bottom.max(block.y + block.height + CELL[1]);
                    block
                }
                (Flow::Line, _) => {
                    let block = Block::measure(text, x, y, measure);
                    x += block.end_x();
                    bottom = bottom.max(y + block.height);
                    block
                }
                _ => {
                    // Deep nesting still leaves room to read.
                    text.width = (text.width - origin).max(text.width * 0.25);
                    let block = Block::measure(text, origin, y, measure);
                    y += block.height;
                    bottom = bottom.max(y);
                    block
                }
            };
            content.push(block);
        }
        let width = match &spec.grid {
            Some(grid) => origin + grid.edges.last().copied().unwrap_or_default(),
            None => content
                .iter()
                .flat_map(|block| block.rows.iter().map(|row| block.x + row.end_x))
                .fold(origin, f32::max),
        };
        Self {
            height: bottom + spec.after,
            width,
            origin,
            spec,
            prefix,
            content,
        }
    }
    fn blocks(&self) -> impl Iterator<Item = &Block> {
        self.prefix.iter().chain(&self.content)
    }
    fn block_at(&self, source: usize) -> &Block {
        self.content
            .iter()
            .rev()
            .find(|block| block.text.source <= source)
            .or(self.prefix.as_ref())
            .unwrap_or(&self.content[0])
    }
    fn caret(&self, source: usize) -> Caret {
        let block = self.block_at(source);
        let mut caret = block.caret(block.text.display(source));
        caret.x += block.x;
        caret.y += block.y;
        if let Some(cell) = &block.text.cell {
            // Bars and padding are not drawn, so the cursor crosses them in even steps.
            let left = self.origin + cell.left;
            let step = |from: usize, to: usize| {
                (source - from) as f32 / to.saturating_sub(from).max(1) as f32
            };
            if source < cell.body.start {
                caret.x = left + (caret.x - left) * step(cell.raw.start, cell.body.start);
            } else if source > cell.body.end {
                let right = left + cell.width;
                caret.x += (right - caret.x) * step(cell.body.end, cell.raw.end);
            }
        }
        caret
    }
    /// The block a vertical motion at `x` passes through, and its rows.
    fn lane(&self, x: f32) -> Vec<(&Block, usize)> {
        let all = |blocks: &[Block]| -> Vec<(usize, usize)> {
            blocks
                .iter()
                .enumerate()
                .flat_map(|(index, block)| (0..block.rows.len()).map(move |row| (index, row)))
                .collect()
        };
        let rows = match self.spec.flow {
            Flow::Stack => all(&self.content),
            Flow::Line | Flow::Cells => {
                let index = self.column(x);
                (0..self.content[index].rows.len())
                    .map(|row| (index, row))
                    .collect()
            }
        };
        rows.into_iter()
            .map(|(index, row)| (&self.content[index], row))
            .collect()
    }
    /// The side-by-side block containing `x`.
    fn column(&self, x: f32) -> usize {
        self.content
            .iter()
            .rposition(|block| match &block.text.cell {
                Some(cell) => self.origin + cell.left <= x,
                None => block.x <= x,
            })
            .unwrap_or(0)
    }
    fn row_index(&self, source: usize) -> usize {
        let block = self.block_at(source);
        let row = block.row_of(block.text.display(source));
        if self.spec.flow != Flow::Stack {
            return row;
        }
        self.content
            .iter()
            .take_while(|other| other.text.source < block.text.source)
            .map(|other| other.rows.len())
            .sum::<usize>()
            + row
    }
    fn hit_row(&self, row: usize, x: f32) -> usize {
        let lane = self.lane(x);
        let (block, row) = lane[row.min(lane.len() - 1)];
        block.hit(row, x - block.x)
    }
    fn hit(&self, x: f32, y: f32) -> usize {
        if let Some(prefix) = &self.prefix
            && x < self.origin
            && y < prefix.y + prefix.height
        {
            return prefix.hit(0, x);
        }
        let lane = self.lane(x);
        let (block, row) = lane
            .iter()
            .rfind(|(block, row)| block.y + block.rows[*row].y <= y)
            .or(lane.first())
            .copied()
            .unwrap();
        block.hit(row, x - block.x)
    }
    /// Rectangles covering a source range, relative to the line.
    fn rects(&self, source: Range<usize>) -> Vec<Rect> {
        let mut rects = Vec::new();
        for block in self.blocks() {
            let range = block.text.display(source.start)..block.text.display(source.end);
            rects.extend(
                block
                    .rects(range)
                    .into_iter()
                    .map(|r| Rect::new(r.x + block.x, r.y + block.y, r.width, r.height)),
            );
            let Some(cell) = &block.text.cell else {
                continue;
            };
            for gap in [cell.raw.start..cell.body.start, cell.body.end..cell.raw.end] {
                let part = source.start.max(gap.start)..source.end.min(gap.end);
                if part.start < part.end {
                    let from = self.caret(part.start);
                    let to = if part.end == cell.raw.end {
                        self.origin + cell.left + cell.width
                    } else {
                        self.caret(part.end).x
                    };
                    rects.push(Rect::new(from.x, from.y, to - from.x, from.height));
                }
            }
        }
        rects
    }
}

#[derive(Default)]
struct Slot {
    laid: Option<Laid>,
    /// Measured, or estimated from the length of the line.
    height: f32,
}

/// What a table's column widths depend on besides its text.
#[derive(Clone, PartialEq)]
struct TableKey {
    reveal: Option<Range<usize>>,
    font_size: f32,
    available: f32,
}

#[derive(Default)]
pub struct LiveView {
    id: String,
    text: String,
    analysis: Analysis,
    slots: Vec<Slot>,
    area: Rect,
    column: Rect,
    font_size: f32,
    wrap: bool,
    gutter: f32,
    mdx: bool,
    /// Column widths by first row, for the current text.
    tables: HashMap<usize, (TableKey, Vec<f32>)>,
    reveal: Range<usize>,
    /// Horizontal position kept across vertical motions, valid at one cursor.
    goal: Option<(usize, f32)>,
    /// Bring the cursor into view when next laid out.
    follow: bool,
    visible: Vec<(usize, f32)>,
    check: Option<(Color, UiImage)>,
}

fn body_line(font_size: f32) -> f32 {
    (font_size * 1.6).round()
}

fn text_style(kind: Kind, font_size: f32, wrap: bool, color: Color) -> TextStyle {
    let (scale, leading) = match kind {
        Kind::Heading(1) => (1.8, 1.35),
        Kind::Heading(2) => (1.5, 1.35),
        Kind::Heading(3) => (1.25, 1.4),
        Kind::Heading(4) => (1.1, 1.45),
        Kind::Code | Kind::Delimiter => (0.9, 1.55),
        Kind::Text | Kind::Heading(_) | Kind::Rule | Kind::Table => (1.0, 1.6),
    };
    let size = font_size * scale;
    TextStyle {
        color,
        font_family: match kind {
            Kind::Code | Kind::Delimiter => "monospace",
            _ => "sans-serif",
        }
        .into(),
        font_size: size,
        line_height: (size * leading).round(),
        weight: if matches!(kind, Kind::Heading(_)) {
            700
        } else {
            400
        },
        wrap: if wrap {
            TextWrap::WordOrGlyph
        } else {
            TextWrap::None
        },
        align: TextAlign::Start,
        ..Default::default()
    }
}

impl LiveView {
    /// Scroll to the cursor at the next layout.
    pub fn follow(&mut self) {
        self.follow = true;
    }
    pub fn stay(&mut self) {
        self.follow = false;
    }
    /// Whether the layout describes this text, so positions can be converted.
    pub fn current(&self, id: &str, doc: &Document) -> bool {
        self.id == id && self.text == doc.text && !self.visible.is_empty()
    }
    /// Lines that fit in the viewport, for page motions.
    pub fn page(&self) -> isize {
        ((self.area.height / body_line(self.font_size)) as isize - 1).max(1)
    }

    /// Bring layout up to date with the document. Cheap when nothing changed.
    pub fn sync(&mut self, doc: &mut Document, env: Env, measure: &mut dyn TextMeasurer) {
        if self.id != env.id {
            *self = Self {
                id: env.id.to_owned(),
                follow: self.follow,
                check: self.check.take(),
                ..Self::default()
            };
        }
        let font_size = env.settings.font_size as f32;
        self.gutter = if env.settings.line_numbers {
            let digits = doc.lines().to_string().len().max(3);
            (((digits + 2) as f32) * font_size * 0.6).ceil()
        } else {
            0.0
        };
        // The scrollbar covers the right edge.
        let width = (env.area.width - self.gutter - SIDE * 2.0).max(80.0);
        let resized = self.column.width != width
            || self.font_size != font_size
            || self.wrap != env.settings.word_wrap;
        self.area = env.area;
        self.font_size = font_size;
        self.wrap = env.settings.word_wrap;
        self.column = Rect::new(
            env.area.x + self.gutter + SIDE,
            env.area.y,
            width,
            env.area.height,
        );
        if self.text != doc.text || self.slots.is_empty() || self.mdx != env.mdx {
            self.edit(doc, env.mdx);
        } else if resized {
            for row in 0..self.slots.len() {
                self.slots[row].height = self.estimate(doc, row);
            }
        }
        if !env.frozen {
            self.reveal = doc.selection();
        }

        doc.scroll_col = 0;
        if self.wrap {
            doc.scroll_x = 0.0;
        }
        doc.scroll_row = doc.scroll_row.min(doc.lines() - 1);
        if std::mem::take(&mut self.follow) {
            self.reach(doc, &env, measure);
        }
        self.settle(doc, &env, measure);

        // One page on each side lets page motions land without another layout.
        let height = env.area.height;
        self.visible.clear();
        let mut y = -doc.scroll_y;
        let mut row = doc.scroll_row;
        while row < doc.lines() && y < height * 2.0 {
            let line = self.ensure(doc, row, &env, measure);
            if y < height {
                self.visible.push((row, y));
            }
            y += line;
            row += 1;
        }
        let last = row;
        let mut above = 0.0;
        let mut first = doc.scroll_row;
        while first > 0 && above < height {
            first -= 1;
            above += self.ensure(doc, first, &env, measure);
        }
        let cursor = doc.row();
        for row in cursor.saturating_sub(2)..(cursor + 3).min(doc.lines()) {
            self.ensure(doc, row, &env, measure);
        }
        for (row, slot) in self.slots.iter_mut().enumerate() {
            if row + KEEP < first || row > last + KEEP {
                slot.laid = None;
            }
        }
    }

    /// Reparse, keeping measured lines outside the edited region.
    fn edit(&mut self, doc: &Document, mdx: bool) {
        let common = |a: &mut dyn Iterator<Item = u8>, b: &mut dyn Iterator<Item = u8>| {
            a.zip(b).take_while(|(a, b)| a == b).count()
        };
        let prefix = common(&mut self.text.bytes(), &mut doc.text.bytes());
        let suffix = common(
            &mut self.text.as_bytes()[prefix..].iter().rev().copied(),
            &mut doc.text.as_bytes()[prefix..].iter().rev().copied(),
        );
        let breaks = |bytes: &[u8]| bytes.iter().filter(|b| **b == b'\n').count();
        let first = breaks(&doc.text.as_bytes()[..prefix]);
        let kept = breaks(&doc.text.as_bytes()[doc.text.len() - suffix..]);
        let end = self.slots.len().saturating_sub(kept).max(first);
        let added = doc.lines().saturating_sub(first + kept);
        self.analysis = markdown::parse(&doc.text, mdx);
        self.tables.clear();
        self.mdx = mdx;
        self.text.clone_from(&doc.text);
        self.slots.splice(
            first.min(self.slots.len())..end.min(self.slots.len()),
            std::iter::repeat_with(Slot::default).take(added),
        );
        self.slots.resize_with(doc.lines(), Slot::default);
        for row in 0..self.slots.len() {
            if self.slots[row].laid.is_none() {
                self.slots[row].height = self.estimate(doc, row);
            }
        }
    }

    fn estimate(&self, doc: &Document, row: usize) -> f32 {
        let kind = self.analysis.lines[row].kind;
        if kind == Kind::Delimiter {
            return 0.0;
        }
        let style = text_style(kind, self.font_size, self.wrap, Color::TEXT);
        let padding = if kind == Kind::Table {
            CELL[1] * 2.0
        } else {
            0.0
        };
        if !self.wrap {
            return style.line_height + padding;
        }
        let length = (doc.end(row) - doc.start(row)) as f32;
        let rows = (length * style.font_size * 0.52 / self.column.width)
            .ceil()
            .max(1.0);
        rows * style.line_height + padding
    }

    fn ensure(
        &mut self,
        doc: &Document,
        row: usize,
        env: &Env,
        measure: &mut dyn TextMeasurer,
    ) -> f32 {
        let columns = match self.analysis.lines[row].kind {
            Kind::Table => self.columns(doc, row, env, measure),
            _ => Vec::new(),
        };
        let spec = self.spec(doc, row, env, columns);
        let slot = &mut self.slots[row];
        if slot.laid.as_ref().is_none_or(|laid| laid.spec != spec) {
            let laid = Laid::new(spec, measure);
            slot.height = laid.height;
            slot.laid = Some(laid);
        }
        slot.height
    }

    fn table(&self, row: usize) -> Option<&markdown::Table> {
        let after = self
            .analysis
            .tables
            .partition_point(|table| table.rows.start <= row);
        let table = &self.analysis.tables[after.checked_sub(1)?];
        table.rows.contains(&row).then_some(table)
    }

    /// Column widths that fit every measured cell of the table around `row`.
    fn columns(
        &mut self,
        doc: &Document,
        row: usize,
        env: &Env,
        measure: &mut dyn TextMeasurer,
    ) -> Vec<f32> {
        let Some(table) = self.table(row) else {
            return Vec::new();
        };
        let rows = table.rows.clone();
        let (start, end) = (doc.start(rows.start), doc.end(rows.end - 1));
        let first = &self.analysis.lines[rows.start];
        let indent = (first.prefix - start) as f32 * self.font_size * 0.6;
        let key = TableKey {
            reveal: (self.reveal.start <= end && self.reveal.end >= start)
                .then(|| self.reveal.clone()),
            font_size: self.font_size,
            available: if self.wrap {
                self.column.width - indent
            } else {
                f32::INFINITY
            },
        };
        if let Some((cached, widths)) = self.tables.get(&rows.start)
            && *cached == key
        {
            return widths.clone();
        }
        let mut widths: Vec<f32> = Vec::new();
        for row in rows.clone().take(TABLE_ROWS) {
            let line = &self.analysis.lines[row];
            if line.kind != Kind::Table {
                continue;
            }
            let (source, start) = (doc.line(row), doc.start(row));
            let style = text_style(line.kind, self.font_size, false, env.palette.fg);
            for (index, cell) in markdown::cells(source, line.prefix - start)
                .into_iter()
                .enumerate()
            {
                let mut text = Text::new(cell.body.start, 16_384.0, style.clone());
                self.runs(&mut text, line, source, start, cell.body, env);
                let width = Block::measure(text, 0.0, 0.0, measure).end_x();
                if index == widths.len() {
                    widths.push(self.font_size * 1.5);
                }
                // Rounding up keeps text that fits from wrapping.
                widths[index] = widths[index].max(width.ceil() + 1.0);
            }
        }
        fit(&mut widths, key.available - 1.0);
        self.tables.insert(rows.start, (key, widths.clone()));
        widths
    }

    /// Scroll until the cursor is inside the viewport.
    fn reach(&mut self, doc: &mut Document, env: &Env, measure: &mut dyn TextMeasurer) {
        let row = doc.row();
        self.ensure(doc, row, env, measure);
        let caret = self.slots[row]
            .laid
            .as_ref()
            .unwrap()
            .caret(doc.cursor - doc.start(row));
        if !self.wrap {
            let right = doc.scroll_x + self.column.width - MARGIN;
            if caret.x < doc.scroll_x + MARGIN {
                doc.scroll_x = (caret.x - MARGIN * 4.0).max(0.0);
            } else if caret.x > right {
                doc.scroll_x += caret.x - right + MARGIN * 4.0;
            }
        }
        let height = self.area.height;
        if row < doc.scroll_row || (row == doc.scroll_row && caret.y - MARGIN < doc.scroll_y) {
            doc.scroll_row = row;
            doc.scroll_y = if row == 0 && caret.y <= TOP {
                0.0
            } else {
                caret.y - MARGIN
            };
            return;
        }
        let mut y = -doc.scroll_y;
        let mut above = doc.scroll_row;
        while above < row && y < height {
            y += self.ensure(doc, above, env, measure);
            above += 1;
        }
        if y + caret.y + caret.height + MARGIN > height {
            doc.scroll_row = row;
            doc.scroll_y = caret.y + caret.height + MARGIN - height;
        }
    }

    /// Turn a pixel offset that left its line into a line and an offset within it.
    fn settle(&mut self, doc: &mut Document, env: &Env, measure: &mut dyn TextMeasurer) {
        let last = doc.lines() - 1;
        for _ in 0..2 {
            while doc.scroll_y < 0.0 && doc.scroll_row > 0 {
                doc.scroll_row -= 1;
                doc.scroll_y += self.ensure(doc, doc.scroll_row, env, measure);
            }
            doc.scroll_y = doc.scroll_y.max(0.0);
            loop {
                let height = self.ensure(doc, doc.scroll_row, env, measure);
                if doc.scroll_y < height || doc.scroll_row == last {
                    break;
                }
                doc.scroll_y -= height;
                doc.scroll_row += 1;
            }
            // Stop at the end of the document.
            let mut below = -doc.scroll_y;
            for row in doc.scroll_row..=last {
                below += self.ensure(doc, row, env, measure);
                if below >= env.area.height {
                    return;
                }
            }
            if doc.scroll_row == 0 && doc.scroll_y == 0.0 {
                return;
            }
            doc.scroll_y -= env.area.height - below;
        }
    }

    fn spec(&self, doc: &Document, row: usize, env: &Env, columns: Vec<f32>) -> Spec {
        let line = &self.analysis.lines[row];
        let start = doc.start(row);
        let source = doc.line(row);
        let palette = &env.palette;
        let style = text_style(line.kind, self.font_size, self.wrap, palette.fg);
        let code = |row: Option<usize>| {
            row.and_then(|row| self.analysis.lines.get(row))
                .is_some_and(|line| line.kind == Kind::Code)
        };
        let edge = |outside: bool| {
            if code(Some(row)) && outside {
                CODE_PAD
            } else {
                0.0
            }
        };
        let pad = [edge(!code(row.checked_sub(1))), edge(!code(Some(row + 1)))];
        let heading = match line.kind {
            Kind::Heading(_) => (self.font_size * 0.3).round(),
            _ => 0.0,
        };
        let mut spec = Spec {
            before: pad[0] + if row == 0 { TOP } else { heading },
            after: pad[1] + if row + 1 == doc.lines() { BOTTOM } else { 0.0 },
            pad,
            code: line.kind == Kind::Code,
            rule: line.kind == Kind::Rule
                && !line.marks.iter().any(|mark| mark.revealed(&self.reveal)),
            flow: if self.wrap { Flow::Stack } else { Flow::Line },
            grid: None,
            prefix: None,
            content: Vec::new(),
            quotes: Vec::new(),
            check: None,
        };
        let prefix_end = line.prefix - start;
        if prefix_end > 0 {
            spec.prefix = Some(self.prefix(source, start, line, &style, env, &mut spec));
        }

        if line.kind == Kind::Delimiter {
            let touched = self.reveal.start <= start + source.len() && self.reveal.end >= start;
            if !touched {
                // The header's bottom border stands in for this row.
                let mut style = style;
                style.line_height = 0.0;
                spec.prefix = None;
                spec.content
                    .push(Text::new(prefix_end, self.column.width, style));
                return spec;
            }
        }
        if line.kind == Kind::Table && !columns.is_empty() {
            self.table_row(line, source, start, row, &columns, env, &mut spec);
            return spec;
        }

        // Long lines are divided at spaces where possible.
        let piece = if self.wrap { PIECE } else { UNWRAPPED_PIECE };
        let mut position = prefix_end;
        loop {
            let mut next = source.len();
            if next - position > piece * 2 {
                next = position + piece;
                while !source.is_char_boundary(next) {
                    next += 1;
                }
                if let Some(space) = source[next..].find(' ').filter(|space| *space < piece / 4) {
                    next += space + 1;
                }
            }
            let mut text = Text::new(position, self.column.width, style.clone());
            self.runs(&mut text, line, source, start, position..next, env);
            spec.content.push(text);
            position = next;
            if position == source.len() {
                return spec;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn table_row(
        &self,
        line: &Line,
        source: &str,
        start: usize,
        row: usize,
        columns: &[f32],
        env: &Env,
        spec: &mut Spec,
    ) {
        let table = self.table(row);
        let mut style = text_style(line.kind, self.font_size, true, env.palette.fg);
        style.wrap = TextWrap::WordOrGlyph;
        let mut edges = vec![0.0];
        for width in columns {
            edges.push(edges.last().unwrap() + width + CELL[0] * 2.0);
        }
        for (index, cell) in markdown::cells(source, line.prefix - start)
            .into_iter()
            .enumerate()
        {
            // Rows past the measured part of a long table can have more cells.
            if index + 1 == edges.len() {
                edges.push(edges.last().unwrap() + self.font_size * 8.0);
            }
            let width = edges[index + 1] - edges[index];
            let mut text = Text::new(cell.raw.start, width - CELL[0] * 2.0, style.clone());
            self.runs(&mut text, line, source, start, cell.body.clone(), env);
            text.cell = Some(CellBox {
                left: edges[index],
                width,
                raw: cell.raw,
                body: cell.body,
                alignment: table
                    .and_then(|table| table.alignments.get(index))
                    .copied()
                    .unwrap_or(Alignment::None),
            });
            spec.content.push(text);
        }
        spec.flow = Flow::Cells;
        spec.grid = Some(Grid {
            edges,
            header: table.is_some_and(|table| table.rows.start == row),
        });
    }

    /// Add part of a line, leaving out syntax the selection does not touch.
    fn runs(
        &self,
        text: &mut Text,
        line: &Line,
        source: &str,
        start: usize,
        part: Range<usize>,
        env: &Env,
    ) {
        let mut edges = vec![part.start, part.end];
        let colors = if line.kind == Kind::Code {
            highlight::within(env.colors, &(start + part.start..start + part.end))
        } else {
            &[]
        };
        for color in colors {
            edges.extend([
                color.range.start.saturating_sub(start),
                color.range.end - start,
            ]);
        }
        for range in line
            .spans
            .iter()
            .map(|(range, _)| range)
            .chain(line.marks.iter().map(|mark| &mark.range))
        {
            edges.extend([range.start - start, range.end - start]);
        }
        edges.retain(|edge| part.start <= *edge && *edge <= part.end);
        edges.sort_unstable();
        edges.dedup();
        for pair in edges.windows(2) {
            let (from, to) = (pair[0], pair[1]);
            let at = start + from;
            let mut flags = line
                .spans
                .iter()
                .filter(|(range, _)| range.contains(&at))
                .fold(0, |flags, (_, style)| flags | style);
            if let Some(mark) = line.marks.iter().find(|mark| mark.range.contains(&at)) {
                if !mark.revealed(&self.reveal) {
                    continue;
                }
                flags |= markdown::MUTED;
            }
            let mut span = span(&text.style, flags, env);
            if flags & markdown::MUTED == 0
                && let Some(color) = colors.iter().find(|color| color.range.contains(&at))
            {
                span.color = Some(env.palette.syntax(color.role));
            }
            let first = text.len();
            let tab_width = env.settings.tab_width as usize;
            text_run(text, &source[from..to], from, tab_width, &span);
            let range = first..text.len();
            for (flag, decoration) in [
                (markdown::CODE, Decoration::Code),
                (markdown::LINK, Decoration::Underline),
                (markdown::STRIKE, Decoration::Strike),
            ] {
                if flags & flag == 0 {
                    continue;
                }
                match text
                    .decorations
                    .iter_mut()
                    .rfind(|(last, kind)| *kind == decoration && last.end == range.start)
                {
                    Some((last, _)) => last.end = range.end,
                    None => text.decorations.push((range.clone(), decoration)),
                }
            }
        }
    }

    fn prefix(
        &self,
        source: &str,
        start: usize,
        line: &Line,
        style: &TextStyle,
        env: &Env,
        spec: &mut Spec,
    ) -> Text {
        // Fixed-width markers keep text still when their source appears.
        let mono = TextSpan {
            color: Some(env.palette.muted),
            font_family: Some("monospace".into()),
            font_size: Some(self.font_size),
            line_height: Some(style.line_height),
            ..Default::default()
        };
        let mut style = style.clone();
        style.wrap = TextWrap::None;
        let mut text = Text::new(0, self.column.width, style);
        let end = line.prefix - start;
        let mut position = 0;
        while position < end {
            let mark = line
                .marks
                .iter()
                .filter(|mark| mark.shown != Shown::Nothing && mark.range.start - start >= position)
                .min_by_key(|mark| mark.range.start)
                .filter(|mark| mark.range.start - start < end);
            let next = mark.map_or(end, |mark| mark.range.start - start);
            // List numbers read as text; the space around markers keeps a fixed width.
            let number = TextSpan {
                color: Some(env.palette.fg),
                font_family: None,
                ..mono.clone()
            };
            let mut from = position;
            for part in source[position..next].split_inclusive(|c: char| c.is_whitespace()) {
                let body = part.trim_end();
                text_run(
                    &mut text,
                    body,
                    from,
                    env.settings.tab_width as usize,
                    &number,
                );
                from += body.len();
                text_run(
                    &mut text,
                    &part[body.len()..],
                    from,
                    env.settings.tab_width as usize,
                    &mono,
                );
                from += part.len() - body.len();
            }
            let Some(mark) = mark else {
                break;
            };
            let range = next..mark.range.end - start;
            position = range.end;
            if mark.revealed(&self.reveal) {
                text.push(&source[range.clone()], range, true, mono.clone());
                continue;
            }
            match mark.shown {
                Shown::Quote => {
                    spec.quotes.push(text.len());
                    text.push(" ", range, false, mono.clone());
                }
                Shown::Bullet => {
                    let accent = TextSpan {
                        color: Some(env.palette.accent),
                        ..mono.clone()
                    };
                    text.push("•", range, false, accent);
                }
                Shown::Check { done, byte } => {
                    spec.check = Some(Check {
                        display: text.len(),
                        done,
                        byte: byte - start,
                    });
                    text.push("  ", range, false, mono.clone());
                }
                Shown::Nothing => {}
            }
        }
        text
    }

    /// Code blocks in a language that can be colored. Empty unless `text` is laid out.
    pub fn code(&self, text: &str) -> Vec<Code> {
        if self.text != text {
            return Vec::new();
        }
        let blocks = self.analysis.code.iter();
        blocks
            .filter_map(|block| {
                // Snippets often leave out the tag that full PHP files start with.
                let tagged = || {
                    block
                        .ranges
                        .iter()
                        .any(|range| text[range.clone()].contains("<?"))
                };
                let name = match block.language.as_str() {
                    "php" if !tagged() => "php_only",
                    name => name,
                };
                Some(Code {
                    grammar: highlight::grammar(name)?,
                    ranges: block.ranges.clone(),
                })
            })
            .collect()
    }

    /// Cursor rectangle in window coordinates.
    pub fn caret(&self, doc: &Document) -> Option<Rect> {
        let row = doc.row();
        let y = self.top(doc, row)?;
        let laid = self.slots.get(row)?.laid.as_ref()?;
        let caret = laid.caret(doc.cursor - doc.start(row));
        Some(Rect::new(
            self.column.x - doc.scroll_x + caret.x,
            self.area.y + y + caret.y,
            2.0,
            caret.height,
        ))
    }
    /// Offset of a line from the top of the viewport.
    fn top(&self, doc: &Document, row: usize) -> Option<f32> {
        let heights = |range: Range<usize>| {
            self.slots
                .get(range)
                .map(|slots| slots.iter().map(|slot| slot.height).sum::<f32>())
        };
        Some(if row >= doc.scroll_row {
            heights(doc.scroll_row..row)? - doc.scroll_y
        } else {
            -heights(row..doc.scroll_row)? - doc.scroll_y
        })
    }
    /// The visible line at a point, and the point relative to it.
    fn locate(&self, doc: &Document, point: [f32; 2]) -> Option<(usize, &Laid, f32, f32)> {
        let y = point[1] - self.area.y;
        let (row, top) = self
            .visible
            .iter()
            .rfind(|(_, top)| *top <= y)
            .or(self.visible.first())?;
        let laid = self.slots[*row].laid.as_ref()?;
        Some((*row, laid, point[0] - self.column.x + doc.scroll_x, y - top))
    }
    pub fn hit(&self, doc: &Document, point: [f32; 2]) -> usize {
        self.locate(doc, point)
            .map_or(doc.cursor, |(row, laid, x, y)| {
                // Events can arrive before an edit has been laid out.
                doc.boundary(doc.start(row) + laid.hit(x, y))
            })
    }
    pub fn link(&self, doc: &Document, point: [f32; 2]) -> Option<&str> {
        let (row, laid, x, y) = self.locate(doc, point)?;
        let (start, end) = (doc.start(row), doc.end(row));
        let first = self
            .analysis
            .links
            .partition_point(|(range, _)| range.start < end);
        self.analysis.links[..first]
            .iter()
            .rev()
            .filter(|(range, _)| range.end > start)
            .find(|(range, _)| {
                let part = range.start.max(start) - start..range.end.min(end) - start;
                laid.rects(part).iter().any(|r| contains(*r, [x, y]))
            })
            .map(|(_, url)| url.as_str())
    }
    /// The byte to change when a drawn checkbox is clicked, and its current state.
    pub fn check(&self, doc: &Document, point: [f32; 2]) -> Option<(usize, bool)> {
        let (row, laid, x, y) = self.locate(doc, point)?;
        let check = laid.spec.check.as_ref()?;
        let mut target = self.check_rect(laid, check);
        target = Rect::new(
            target.x - 3.0,
            target.y - 3.0,
            target.width + 6.0,
            target.height + 6.0,
        );
        let byte = doc.start(row) + check.byte;
        let current = matches!(doc.text.as_bytes().get(byte), Some(b' ' | b'x' | b'X'));
        (current && contains(target, [x, y])).then_some((byte, check.done))
    }
    fn check_rect(&self, laid: &Laid, check: &Check) -> Rect {
        let block = laid.prefix.as_ref().unwrap();
        let caret = block.caret(check.display);
        let size = (self.font_size * 0.95).round();
        Rect::new(
            block.x + caret.x + 1.0,
            (block.y + caret.y + (caret.height - size) / 2.0).round(),
            size,
            size,
        )
    }

    /// Move the cursor by visual rows, keeping its horizontal position.
    pub fn vertical(&mut self, doc: &mut Document, delta: isize, extend: bool) {
        let mut line = doc.row();
        let Some(laid) = self.slots.get(line).and_then(|slot| slot.laid.as_ref()) else {
            return;
        };
        let source = doc.cursor - doc.start(line);
        let x = self
            .goal
            .filter(|(cursor, _)| *cursor == doc.cursor)
            .map_or_else(|| laid.caret(source).x, |(_, x)| x);
        let mut row = laid.row_index(source);
        let count = |line: usize| {
            self.slots[line]
                .laid
                .as_ref()
                .map_or(1, |laid| laid.lane(x).len())
        };
        for _ in 0..delta.unsigned_abs() {
            if delta > 0 {
                if row + 1 < count(line) {
                    row += 1;
                } else if line + 1 < doc.lines() {
                    line += 1;
                    row = 0;
                } else {
                    break;
                }
            } else if row > 0 {
                row -= 1;
            } else if line > 0 {
                line -= 1;
                row = count(line) - 1;
            } else {
                break;
            }
        }
        let target = self.slots[line]
            .laid
            .as_ref()
            .map_or(0, |laid| laid.hit_row(row, x));
        doc.place(doc.start(line) + target, extend);
        self.goal = Some((doc.cursor, x));
    }
    /// Keep the horizontal goal after the caller adjusted where a motion landed.
    pub fn retarget(&mut self, cursor: usize) {
        if let Some((goal, _)) = &mut self.goal {
            *goal = cursor;
        }
    }

    /// Whether a point is over the line numbers.
    pub fn in_gutter(&self, point: [f32; 2]) -> bool {
        point[0] < self.area.x + self.gutter
    }
    /// How far the visible lines extend past the right edge.
    fn overflow(&self) -> f32 {
        if self.wrap {
            return 0.0;
        }
        let width = self
            .visible
            .iter()
            .filter_map(|(row, _)| self.slots[*row].laid.as_ref())
            .map(|laid| laid.width)
            .fold(0.0, f32::max);
        (width + MARGIN - self.column.width).max(0.0)
    }
    /// Whether a point is over the horizontal scrollbar.
    pub fn on_scrollbar(&self, doc: &Document, point: [f32; 2]) -> bool {
        (self.overflow() > 0.0 || doc.scroll_x > 0.0)
            && point[1] > self.area.y + self.area.height - 10.0
    }
    pub fn scroll_across(&self, doc: &mut Document, delta: f32) {
        doc.scroll_x = (doc.scroll_x + delta).clamp(0.0, self.overflow());
    }
    /// Jump across to where the horizontal scrollbar was dragged.
    pub fn scroll_across_to(&self, doc: &mut Document, x: f32) {
        let left = self.area.x + self.gutter;
        let fraction = (x - left) / (self.area.width - self.gutter).max(1.0);
        doc.scroll_x = self.overflow() * fraction.clamp(0.0, 1.0);
    }

    /// Jump to a fraction of the document, from the scrollbar.
    pub fn scroll_to(&self, doc: &mut Document, fraction: f32) {
        let total: f32 = self.slots.iter().map(|slot| slot.height).sum();
        let mut target = (total - self.area.height).max(0.0) * fraction.clamp(0.0, 1.0);
        for (row, slot) in self.slots.iter().enumerate() {
            if target < slot.height || row + 1 == self.slots.len() {
                doc.scroll_row = row;
                doc.scroll_y = target;
                return;
            }
            target -= slot.height;
        }
    }

    pub fn paint(
        &mut self,
        list: &mut Vec<DisplayCommand>,
        doc: &Document,
        settings: &Settings,
        palette: Palette,
        (focused, block_cursor, preedit): (bool, bool, &str),
    ) {
        let window = self.area;
        rect(list, window, palette.bg, window);
        let gutter = Rect::new(window.x, window.y, self.gutter, window.height);
        rect(list, gutter, palette.surface, window);
        // Text scrolled sideways stays out of the gutter.
        let area = Rect::new(
            window.x + self.gutter,
            window.y,
            (window.width - self.gutter - 10.0).max(0.0),
            window.height,
        );
        let selection = doc.selection();
        let cursor_row = doc.row();
        let caret = self.caret(doc);
        // One rectangle per code block, so no seams show between its lines.
        let mut bands: Vec<(f32, f32)> = Vec::new();
        for (row, top) in &self.visible {
            let laid = self.slots[*row].laid.as_ref().unwrap();
            let spec = &laid.spec;
            if !spec.code {
                continue;
            }
            let from = area.y + top + spec.before - spec.pad[0];
            let to = area.y + top + laid.height - spec.after + spec.pad[1];
            match bands.last_mut() {
                Some((_, end)) if (*end - from).abs() < 0.5 => *end = to,
                _ => bands.push((from, to)),
            }
        }
        for (from, to) in bands {
            rect(
                list,
                Rect::new(area.x, from, area.width, to - from),
                palette.code,
                area,
            );
        }
        for (row, top) in &self.visible {
            let laid = self.slots[*row].laid.as_ref().unwrap();
            let spec = &laid.spec;
            let (x, y) = (self.column.x - doc.scroll_x, area.y + top);
            let start = doc.start(*row);
            let place = |r: Rect| Rect::new(x + r.x, y + r.y, r.width, r.height);
            let inner = laid.height - spec.before - spec.after;
            if settings.line_numbers && inner >= self.font_size {
                let first = laid.content[0].rows[0].height;
                let top = if spec.grid.is_some() { CELL[1] } else { 0.0 };
                let number = if settings.relative_numbers && *row != cursor_row {
                    row.abs_diff(cursor_row)
                } else {
                    row + 1
                };
                let mut style = crate::paint::style(
                    self.font_size,
                    true,
                    if *row == cursor_row {
                        palette.fg
                    } else {
                        palette.muted
                    },
                );
                style.align = TextAlign::End;
                style.line_height = style.line_height.min(first);
                let bounds = Rect::new(
                    gutter.x + 2.0,
                    y + spec.before + top,
                    gutter.width - 12.0,
                    first,
                );
                crate::paint::text(list, bounds, number.to_string(), style, gutter);
            }
            if settings.highlight_line && *row == cursor_row {
                rect(
                    list,
                    Rect::new(area.x, y + spec.before, area.width, inner),
                    palette.surface,
                    area,
                );
            }
            if let Some(grid) = &spec.grid {
                let right = laid.width - laid.origin;
                if grid.header {
                    let fill = Rect::new(laid.origin, spec.before, right, inner);
                    rect(list, place(fill), palette.code, area);
                    let top = Rect::new(laid.origin, spec.before, right, 1.0);
                    rect(list, place(top), palette.border, area);
                }
                let bottom = Rect::new(laid.origin, spec.before + inner - 1.0, right, 1.0);
                rect(list, place(bottom), palette.border, area);
                for edge in &grid.edges {
                    let line = Rect::new(laid.origin + edge, spec.before, 1.0, inner);
                    rect(list, place(line), palette.border, area);
                }
            }
            if let Some(prefix) = &laid.prefix {
                for quote in &spec.quotes {
                    let bar = Rect::new(
                        prefix.caret(*quote).x + 2.0,
                        spec.before,
                        3.0,
                        laid.height - spec.before - spec.after,
                    );
                    rect(list, place(bar), palette.accent, area);
                }
            }
            if spec.rule {
                let line = Rect::new(
                    0.0,
                    ((spec.before + laid.height - spec.after) / 2.0).round(),
                    self.column.width,
                    1.0,
                );
                rect(list, place(line), palette.muted, area);
            }
            for block in laid.blocks() {
                for (range, decoration) in &block.text.decorations {
                    if *decoration != Decoration::Code {
                        continue;
                    }
                    for r in block.rects(range.clone()) {
                        let inset = (r.height * 0.12).round();
                        list.push(DisplayCommand::Shape {
                            bounds: place(Rect::new(
                                block.x + r.x - 2.0,
                                block.y + r.y + inset,
                                r.width + 4.0,
                                r.height - inset * 2.0,
                            )),
                            paint: ShapePaint {
                                radii: CornerRadii::uniform(4.0),
                                ..ShapePaint::fill(palette.code)
                            },
                            transform: Transform2D::IDENTITY,
                            clip: Some(area),
                        });
                    }
                }
            }
            let end = doc.end(*row);
            if selection.start <= end && selection.end > start && !selection.is_empty() {
                let part = selection.start.max(start) - start..selection.end.min(end) - start;
                for r in laid.rects(part) {
                    rect(list, place(r), palette.selected, area);
                }
                // The selected line break.
                if selection.end > end {
                    let caret = laid.caret(end - start);
                    let r = Rect::new(caret.x, caret.y, 6.0, caret.height);
                    rect(list, place(r), palette.selected, area);
                }
            }

            let under = (focused && block_cursor && *row == cursor_row).then(|| {
                let source = doc.cursor - start;
                let length = doc.text[doc.cursor..end]
                    .graphemes(true)
                    .next()
                    .map_or(0, str::len);
                let r = laid.rects(source..source + length).first().copied();
                let caret = laid.caret(source);
                let r = r.filter(|r| r.width > 0.5).unwrap_or(Rect::new(
                    caret.x,
                    caret.y,
                    self.font_size * 0.6,
                    caret.height,
                ));
                rect(list, place(r), palette.accent, area);
                source..source + length
            });
            for block in laid.blocks() {
                let bounds = place(Rect::new(
                    block.x,
                    block.y,
                    block.text.width.max(block.end_x() + 2.0),
                    // Extra room would centre a single row vertically.
                    block.height,
                ));
                if block.text.spans.is_empty()
                    || bounds.y >= area.y + area.height
                    || bounds.y + bounds.height <= area.y
                    || bounds.x >= area.x + area.width
                    || bounds.x + bounds.width <= area.x
                {
                    continue;
                }
                let mut spans = block.text.spans.clone();
                if let Some(under) = &under {
                    let range = block.text.display(under.start)..block.text.display(under.end);
                    recolor(&mut spans, range, palette.on_accent);
                }
                list.push(DisplayCommand::RichText {
                    bounds,
                    spans,
                    style: block.text.style.clone(),
                    transform: Transform2D::IDENTITY,
                    clip: Some(area),
                });
                for (range, decoration) in &block.text.decorations {
                    let (offset, color) = match decoration {
                        Decoration::Code => continue,
                        Decoration::Underline => (0.8, palette.accent),
                        Decoration::Strike => (0.53, palette.muted),
                    };
                    for r in block.rects(range.clone()) {
                        let line = Rect::new(
                            block.x + r.x,
                            (block.y + r.y + r.height * offset).round(),
                            r.width,
                            1.0,
                        );
                        rect(list, place(line), color, area);
                    }
                }
            }
            if settings.show_whitespace {
                let source = doc.line(*row);
                for block in laid.blocks() {
                    for segment in &block.text.segments {
                        let Some(drawn) = source.get(segment.source.clone()) else {
                            continue;
                        };
                        // Drawn markers are not whitespace, even if their source has some.
                        if !segment.exact && drawn != "\t" {
                            continue;
                        }
                        for (offset, _) in drawn.match_indices([' ', '\t']) {
                            let at = segment.display.start + offset;
                            let tab = drawn == "\t";
                            let end = if tab { segment.display.end } else { at + 1 };
                            for r in block.rects(at..end) {
                                let size = if tab { [r.width - 4.0, 1.0] } else { [2.0; 2] };
                                let dot = Rect::new(
                                    block.x + r.x + (r.width - size[0]) / 2.0,
                                    (block.y + r.y + (r.height - size[1]) / 2.0).round(),
                                    size[0],
                                    size[1],
                                );
                                rect(list, place(dot), palette.muted, area);
                            }
                        }
                    }
                }
            }
            if let Some(check) = &spec.check {
                let bounds = place(self.check_rect(laid, check));
                let paint = ShapePaint {
                    fill: check.done.then_some(palette.accent),
                    border: Some(Border {
                        color: if check.done {
                            palette.accent
                        } else {
                            palette.muted
                        },
                        width: 1.5,
                    }),
                    radii: CornerRadii::uniform(4.0),
                    ..Default::default()
                };
                list.push(DisplayCommand::Shape {
                    bounds,
                    paint,
                    transform: Transform2D::IDENTITY,
                    clip: Some(area),
                });
                if check.done
                    && let Some(image) = tick(&mut self.check, palette.on_accent)
                {
                    list.push(DisplayCommand::Image {
                        bounds,
                        image,
                        style: ImageStyle::default(),
                        transform: Transform2D::IDENTITY,
                        clip: Some(area),
                    });
                }
            }
        }

        if focused && let Some(caret) = caret {
            if !block_cursor {
                let inset = (caret.height * 0.1).round();
                rect(
                    list,
                    Rect::new(caret.x, caret.y + inset, 2.0, caret.height - inset * 2.0),
                    palette.accent,
                    area,
                );
            }
            if !preedit.is_empty() {
                let mut style = text_style(
                    self.analysis.lines[cursor_row].kind,
                    self.font_size,
                    false,
                    palette.fg,
                );
                style.wrap = TextWrap::None;
                // Composed text covers what follows it until it is committed.
                let width = preedit.graphemes(true).count() as f32 * style.font_size;
                let bounds = Rect::new(caret.x, caret.y, width, caret.height);
                rect(list, bounds, palette.selected, area);
                rect(
                    list,
                    Rect::new(caret.x, caret.y + caret.height - 2.0, width, 1.0),
                    palette.accent,
                    area,
                );
                crate::paint::text(list, bounds, preedit, style, area);
            }
        }

        let total: f32 = self.slots.iter().map(|slot| slot.height).sum();
        if total > area.height {
            let above: f32 = self.slots[..doc.scroll_row]
                .iter()
                .map(|slot| slot.height)
                .sum::<f32>()
                + doc.scroll_y;
            let height = (area.height * area.height / total).max(22.0);
            let y = (area.height - height) * (above / (total - area.height)).clamp(0.0, 1.0);
            rect(
                list,
                Rect::new(window.x + window.width - 8.0, area.y + y, 6.0, height),
                palette.muted,
                window,
            );
        }
        let overflow = self.overflow().max(doc.scroll_x);
        if overflow > 0.0 {
            let width = (area.width * area.width / (area.width + overflow)).max(22.0);
            let x = area.x + (area.width - width) * doc.scroll_x / overflow;
            rect(
                list,
                Rect::new(x, window.y + window.height - 7.0, width, 5.0),
                palette.muted,
                window,
            );
        }
    }
}

/// Shrink the widest columns until the table fits, leaving narrow ones alone.
fn fit(widths: &mut [f32], available: f32) {
    let room = available - widths.len() as f32 * CELL[0] * 2.0;
    if widths.iter().sum::<f32>() <= room {
        return;
    }
    let mut order: Vec<usize> = (0..widths.len()).collect();
    order.sort_by(|a, b| widths[*a].total_cmp(&widths[*b]));
    let mut left = room;
    for (done, index) in order.iter().enumerate() {
        let share = (left / (order.len() - done) as f32).floor().max(40.0);
        widths[*index] = widths[*index].min(share);
        left -= widths[*index];
    }
}

fn span(style: &TextStyle, flags: u8, env: &Env) -> TextSpan {
    let code = flags & markdown::CODE != 0;
    TextSpan {
        text: String::new(),
        color: Some(if flags & markdown::MUTED != 0 {
            env.palette.muted
        } else if flags & markdown::LINK != 0 {
            env.palette.accent
        } else {
            env.palette.fg
        }),
        weight: if flags & markdown::BOLD != 0 {
            700
        } else {
            style.weight
        },
        font_family: code.then(|| "monospace".into()),
        font_style: (flags & markdown::ITALIC != 0).then_some(FontStyle::Italic),
        font_size: Some(if code && style.font_family != "monospace" {
            style.font_size * 0.9
        } else {
            style.font_size
        }),
        line_height: Some(style.line_height),
    }
}

/// Add source text, drawing tabs as spaces up to the next stop.
fn text_run(text: &mut Text, source: &str, offset: usize, width: usize, span: &TextSpan) {
    let mut position = offset;
    for (index, part) in source.split('\t').enumerate() {
        if index > 0 {
            let column = text
                .spans
                .iter()
                .map(|span| span.text.chars().count())
                .sum::<usize>();
            let width = width.max(1);
            let spaces = " ".repeat(width - column % width);
            text.push(&spaces, position..position + 1, false, span.clone());
            position += 1;
        }
        if !part.is_empty() {
            text.push(part, position..position + part.len(), true, span.clone());
            position += part.len();
        }
    }
}

/// Change the color of a display range without changing its text.
fn recolor(spans: &mut Vec<TextSpan>, range: Range<usize>, color: Color) {
    let mut start = 0;
    let mut result = Vec::with_capacity(spans.len() + 2);
    for span in spans.drain(..) {
        let end = start + span.text.len();
        let from = range.start.clamp(start, end) - start;
        let to = range.end.clamp(start, end) - start;
        for (part, under) in [(0..from, false), (from..to, true), (to..end - start, false)] {
            if part.is_empty() {
                continue;
            }
            let mut piece = TextSpan {
                text: span.text[part].to_owned(),
                ..span.clone()
            };
            if under {
                piece.color = Some(color);
            }
            result.push(piece);
        }
        start = end;
    }
    *spans = result;
}

fn tick(cache: &mut Option<(Color, UiImage)>, color: Color) -> Option<UiImage> {
    if cache.as_ref().is_none_or(|(cached, _)| *cached != color) {
        let svg = format!(
            "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16'><path d='M4 8.4 6.8 11 12 5.2' \
             fill='none' stroke='#{:02x}{:02x}{:02x}' stroke-width='2' stroke-linecap='round' \
             stroke-linejoin='round'/></svg>",
            color.red, color.green, color.blue
        );
        *cache = Some((color, UiImage::from_svg(&svg, 64, 64)?));
    }
    cache.as_ref().map(|(_, image)| image.clone())
}

#[cfg(test)]
pub(crate) mod tests;
