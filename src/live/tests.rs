use super::*;
use knave_ui::toolkit::TextLayout;

/// Fixed-advance text that wraps at spaces, reporting carets like the renderer does.
pub(crate) struct Grid {
    pub(crate) measured: usize,
}

impl TextMeasurer for Grid {
    fn measure(&mut self, text: &str, style: &TextStyle, width: f32) -> TextLayout {
        self.measure_spans(
            &[TextSpan {
                text: text.into(),
                ..Default::default()
            }],
            style,
            width,
        )
    }
    fn measure_spans(&mut self, spans: &[TextSpan], style: &TextStyle, width: f32) -> TextLayout {
        self.measured += 1;
        let cells: Vec<(char, f32)> = spans
            .iter()
            .flat_map(|span| {
                let advance = span.font_size.unwrap_or(style.font_size) * 0.5;
                span.text.chars().map(move |c| (c, advance))
            })
            .collect();
        let mut carets = Vec::new();
        let (mut byte, mut x, mut y) = (0, 0.0, 0.0);
        let mut widest = 0.0f32;
        for (index, (c, advance)) in cells.iter().enumerate() {
            let word_start = index > 0 && cells[index - 1].0 == ' ' && *c != ' ';
            let word: f32 = cells[index..]
                .iter()
                .take_while(|(c, _)| *c != ' ')
                .map(|(_, advance)| advance)
                .sum();
            let fits = style.wrap == TextWrap::None || x + advance <= width || x == 0.0;
            if style.wrap != TextWrap::None
                && ((word_start && x + word > width && word <= width) || (!fits && *c != ' '))
            {
                carets.push(Caret {
                    byte,
                    x,
                    y,
                    height: style.line_height,
                });
                x = 0.0;
                y += style.line_height;
            }
            carets.push(Caret {
                byte,
                x,
                y,
                height: style.line_height,
            });
            x += advance;
            byte += c.len_utf8();
            widest = widest.max(x);
        }
        carets.push(Caret {
            byte,
            x,
            y,
            height: style.line_height,
        });
        carets.dedup_by_key(|caret| caret.byte);
        TextLayout {
            size: [widest, y + style.line_height],
            carets,
        }
    }
}

const PALETTE: Palette = Palette {
    bg: Color::BACKGROUND,
    fg: Color::TEXT,
    muted: Color::rgba(1, 1, 1, 255),
    accent: Color::rgba(2, 2, 2, 255),
    on_accent: Color::rgba(3, 3, 3, 255),
    surface: Color::rgba(4, 4, 4, 255),
    selected: Color::rgba(5, 5, 5, 255),
    code: Color::rgba(6, 6, 6, 255),
    border: Color::rgba(7, 7, 7, 255),
    syntax: [Color::rgba(8, 8, 8, 255); 7],
};

struct Harness {
    doc: Document,
    view: LiveView,
    grid: Grid,
    area: Rect,
    frozen: bool,
    settings: Settings,
    colors: Vec<Span>,
}

impl Harness {
    fn new(text: &str, cursor: usize) -> Self {
        let mut doc = Document::new(text);
        doc.place(cursor, false);
        let mut harness = Self {
            doc,
            view: LiveView::default(),
            grid: Grid { measured: 0 },
            area: Rect::new(10.0, 50.0, 400.0, 300.0),
            frozen: false,
            settings: Settings {
                word_wrap: true,
                line_numbers: false,
                highlight_line: false,
                ..Default::default()
            },
            colors: Vec::new(),
        };
        harness.sync();
        harness
    }
    fn sync(&mut self) {
        let env = Env {
            id: "a",
            mdx: false,
            area: self.area,
            settings: &self.settings,
            colors: &self.colors,
            palette: PALETTE,
            frozen: self.frozen,
        };
        self.view.sync(&mut self.doc, env, &mut self.grid);
    }
    fn place(&mut self, cursor: usize) {
        self.doc.place(cursor, false);
        self.view.follow();
        self.sync();
    }
    fn commands(&mut self) -> Vec<DisplayCommand> {
        let mut list = Vec::new();
        self.view.paint(
            &mut list,
            &self.doc,
            &self.settings,
            PALETTE,
            (true, false, ""),
        );
        list
    }
    fn painted(&mut self) -> Vec<String> {
        self.commands()
            .into_iter()
            .filter_map(|command| match command {
                DisplayCommand::RichText { spans, .. } => {
                    Some(spans.iter().map(|span| span.text.as_str()).collect())
                }
                _ => None,
            })
            .collect()
    }
}

#[test]
fn syntax_appears_only_at_the_cursor_and_headings_are_larger() {
    let mut h = Harness::new("# Title\nsome **bold** text\n- item", 33);
    assert_eq!(h.painted(), ["Title", "some bold text", "• ", "item"]);
    let sizes: Vec<_> = h
        .commands()
        .into_iter()
        .filter_map(|command| match command {
            DisplayCommand::RichText { spans, .. } => Some(spans),
            _ => None,
        })
        .collect();
    assert!(sizes[0][0].font_size > sizes[1][0].font_size);
    assert_eq!(sizes[0][0].weight, 700);
    assert_eq!(
        sizes[1].iter().map(|span| span.weight).collect::<Vec<_>>(),
        [400, 700, 400]
    );
    h.place(3);
    assert_eq!(h.painted(), ["# Title", "some bold text", "• ", "item"]);
    h.place(16);
    assert_eq!(h.painted(), ["Title", "some **bold** text", "• ", "item"]);
}

#[test]
fn every_visible_position_survives_a_round_trip_through_the_layout() {
    let text = "# Heading é\n> quoted **bold** and `code` that is long enough to wrap onto rows\n\
                - [ ] task with [a link](https://example.com) inside\n\n\tindented 界 text\n1. one";
    let mut h = Harness::new(text, 0);
    for (byte, _) in text.char_indices().chain([(text.len(), ' ')]) {
        h.place(byte);
        let caret = h.view.caret(&h.doc).unwrap();
        let point = [caret.x, caret.y + caret.height / 2.0];
        let hit = h.view.hit(&h.doc, point);
        // The cursor reveals its own syntax, so its position is always drawn. A tab is a
        // single stop, and positions inside a replaced marker share one place.
        let again = {
            h.doc.place(hit, false);
            h.view.caret(&h.doc).unwrap()
        };
        assert_eq!((caret.x, caret.y), (again.x, again.y), "byte {byte}");
    }
}

#[test]
fn wrapped_rows_share_one_line_and_vertical_motion_keeps_its_column() {
    let text = "short\n".to_owned() + &"word ".repeat(60) + "\nend of it all";
    let mut h = Harness::new(&text, 3);
    let x = h.view.caret(&h.doc).unwrap().x;
    h.view.vertical(&mut h.doc, 1, false);
    let row = h.doc.row();
    assert_eq!(row, 1);
    let mut rows = 0;
    while h.doc.row() == 1 {
        let caret = h.view.caret(&h.doc).unwrap();
        assert!((caret.x - x).abs() <= 8.0);
        h.view.vertical(&mut h.doc, 1, false);
        rows += 1;
        assert!(rows < 50);
    }
    assert!(rows > 3);
    assert_eq!(h.doc.row(), 2);
    h.view.vertical(&mut h.doc, -(rows + 1), false);
    assert_eq!(h.doc.cursor, 3);
    // A cursor before the first word of a wrapped row is drawn on that row.
    let laid = h.view.slots[1].laid.as_ref().unwrap();
    let second = laid.content[0].rows[1].clone();
    let start = laid.content[0].carets[second.carets.start].byte;
    let caret = laid.caret(start);
    assert_eq!((caret.x, caret.y), (0.0, second.y));
    assert_eq!(&h.doc.line(1)[start - 1..start + 1], " w");
}

#[test]
fn scrolling_crosses_lines_and_stops_at_both_ends() {
    let text = "# Heading\nparagraph **text**\n\n".repeat(100);
    let mut h = Harness::new(&text, 0);
    h.doc.scroll_y += 1000.0;
    h.sync();
    assert!(h.doc.scroll_row > 10);
    h.doc.scroll_y -= 100_000.0;
    h.sync();
    assert_eq!((h.doc.scroll_row, h.doc.scroll_y), (0, 0.0));
    h.doc.scroll_y += 100_000.0;
    h.sync();
    let bottom = {
        let (row, top) = *h.view.visible.last().unwrap();
        assert_eq!(row, h.doc.lines() - 1);
        top + h.view.slots[row].height
    };
    assert!((bottom - h.area.height).abs() < 1.0, "{bottom}");
    h.view.scroll_to(&mut h.doc, 0.5);
    h.sync();
    assert!((100..200).contains(&h.doc.scroll_row));
    // A short document does not scroll.
    let mut h = Harness::new("a\nb", 0);
    h.doc.scroll_y += 500.0;
    h.sync();
    assert_eq!((h.doc.scroll_row, h.doc.scroll_y), (0, 0.0));
}

#[test]
fn the_cursor_is_followed_in_both_directions() {
    let text = "# Heading\nparagraph\n".repeat(300);
    let mut h = Harness::new(&text, 0);
    let inside = |h: &Harness| {
        let caret = h.view.caret(&h.doc).unwrap();
        caret.y >= h.area.y && caret.y + caret.height <= h.area.y + h.area.height
    };
    for cursor in [text.len(), 0, text.len() / 2, text.len() / 2 + 200, 40] {
        h.place(cursor);
        assert!(inside(&h), "cursor {cursor}");
    }
    let row = h.doc.scroll_row;
    h.doc.scroll_y += 2000.0;
    h.sync();
    assert!(h.doc.scroll_row > row, "scrolling away does not snap back");
}

#[test]
fn an_edit_measures_only_the_lines_it_changed() {
    let text = "plain paragraph\n".repeat(20_000);
    let mut h = Harness::new(&text, 0);
    let opened = h.grid.measured;
    assert!(opened < 100, "{opened}");
    h.sync();
    assert_eq!(h.grid.measured, opened);
    h.doc.insert("x", true);
    h.sync();
    assert_eq!(h.grid.measured, opened + 1);
    h.doc.insert("\n", true);
    h.sync();
    // The new line, and the first line losing its top margin.
    assert!(h.grid.measured <= opened + 5, "{}", h.grid.measured);
    assert_eq!(h.view.slots.len(), h.doc.lines());
}

#[test]
fn dragging_keeps_syntax_still_until_the_pointer_is_released() {
    let mut h = Harness::new("a **b** c\nend", 11);
    h.frozen = true;
    h.doc.place(3, false);
    h.sync();
    assert_eq!(h.painted()[0], "a b c");
    h.frozen = false;
    h.sync();
    assert_eq!(h.painted()[0], "a **b** c");
}

#[test]
fn checkboxes_and_links_are_found_where_they_are_drawn() {
    let text = "end\n- [ ] see [docs](https://example.com) now\n- [x] done";
    let mut h = Harness::new(text, 0);
    let (row, top) = h.view.visible[1];
    let laid = h.view.slots[row].laid.as_ref().unwrap();
    let check = h.view.check_rect(laid, laid.spec.check.as_ref().unwrap());
    let origin = [h.view.column.x, h.area.y + top];
    let point = [origin[0] + check.x + 4.0, origin[1] + check.y + 4.0];
    assert_eq!(h.view.check(&h.doc, point), Some((7, false)));
    let content = laid.content[0].x;
    let y = origin[1] + 8.0;
    // "see docs now", eight pixels per character.
    let at = |index: f32| [origin[0] + content + index * 8.0 + 4.0, y];
    assert_eq!(h.view.link(&h.doc, at(1.0)), None);
    assert_eq!(h.view.link(&h.doc, at(5.0)), Some("https://example.com"));
    assert_eq!(h.view.link(&h.doc, at(9.0)), None);
    assert_eq!(h.view.check(&h.doc, at(5.0)), None);
    assert!(h.painted().iter().any(|line| line == "see docs now"));
}

#[test]
fn a_very_long_line_is_split_but_stays_one_line() {
    let text = "word ".repeat(10_000);
    let mut h = Harness::new(&text, text.len());
    let laid = h.view.slots[0].laid.as_ref().unwrap();
    assert!(laid.content.len() > 5);
    assert!(
        laid.content
            .iter()
            .all(|block| block.text.len() <= PIECE * 2)
    );
    h.view.follow();
    h.sync();
    let caret = h.view.caret(&h.doc).unwrap();
    assert!(caret.y > h.area.y && caret.y < h.area.y + h.area.height);
    let bytes: usize = h.painted().iter().map(String::len).sum();
    assert!(bytes <= PIECE * 4, "{bytes}");
}

#[test]
fn selections_cover_text_across_lines() {
    let mut h = Harness::new("one\n**two**\nthree", 0);
    h.doc.select_all();
    h.sync();
    let selected = h
        .commands()
        .into_iter()
        .filter(|command| {
            matches!(command, DisplayCommand::Shape { paint, .. } if paint.fill == Some(PALETTE.selected))
        })
        .count();
    // Text on three lines, and two line breaks.
    assert_eq!(selected, 5);
    assert_eq!(h.painted(), ["one", "**two**", "three"]);
}

const TABLE: &str = "| Name | Meaning |\n| --- | ---: |\n| **Done** | merged |\n| x | y |\nend";

fn table_edges(h: &Harness, row: usize) -> Vec<f32> {
    let laid = h.view.slots[row].laid.as_ref().unwrap();
    laid.spec.grid.as_ref().unwrap().edges.clone()
}

#[test]
fn table_cells_line_up_and_hide_their_bars() {
    let mut h = Harness::new(TABLE, TABLE.len());
    assert_eq!(
        h.painted(),
        ["Name", "Meaning", "Done", "merged", "x", "y", "end"]
    );
    assert_eq!(table_edges(&h, 0), table_edges(&h, 2));
    assert_eq!(table_edges(&h, 0), table_edges(&h, 3));
    assert_eq!(h.view.slots[1].height, 0.0);
    // The second column is aligned right.
    let laid = h.view.slots[3].laid.as_ref().unwrap();
    let edge = *table_edges(&h, 3).last().unwrap();
    assert!((laid.content[1].x + laid.content[1].end_x() + CELL[0] - edge).abs() < 1.5);
    // The row under the header appears as source while it is being edited.
    h.place(TABLE.find("---").unwrap());
    assert!(h.painted().contains(&"| --- | ---: |".to_owned()));
    assert!(h.view.slots[1].height > 10.0);
}

#[test]
fn every_byte_of_a_table_row_has_its_own_cursor_position() {
    for text in [
        TABLE,
        "|a||\n|-|-|\n|  |é界|",
        "a | b\n- | -\nc | d | extra",
    ] {
        let mut h = Harness::new(text, 0);
        for (byte, c) in text.char_indices().filter(|(_, c)| *c != '\n') {
            // Moving the cursor can reveal syntax, so compare within one layout.
            h.place(byte);
            let row = h.doc.row();
            let start = h.doc.start(row);
            let laid = h.view.slots[row].laid.as_ref().unwrap();
            let (x, next) = (
                laid.caret(byte - start).x,
                laid.caret(byte - start + c.len_utf8()).x,
            );
            assert!(next > x, "{text:?} byte {byte}: {x} then {next}");
            let in_text = laid.content.iter().any(|block| {
                block
                    .text
                    .cell
                    .as_ref()
                    .is_none_or(|cell| cell.body.contains(&(byte - start)))
            });
            if in_text {
                let caret = h.view.caret(&h.doc).unwrap();
                assert_eq!(h.view.hit(&h.doc, [caret.x, caret.y + 4.0]), byte);
            }
        }
    }
}

#[test]
fn wide_tables_wrap_inside_cells_only_when_wrapping() {
    let long = "word ".repeat(40);
    let text = format!("end\n\n| a | b |\n|---|---|\n| short | {long} |");
    let mut h = Harness::new(&text, 0);
    let rows = |h: &Harness| h.view.slots[4].laid.as_ref().unwrap().content[1].rows.len();
    assert!(rows(&h) > 3);
    assert!(*table_edges(&h, 4).last().unwrap() <= h.view.column.width);
    // The narrow column keeps its natural width.
    let laid = h.view.slots[4].laid.as_ref().unwrap();
    assert_eq!(laid.content[0].rows.len(), 1);
    h.settings.word_wrap = false;
    h.sync();
    assert_eq!(rows(&h), 1);
    assert!(*table_edges(&h, 4).last().unwrap() > h.view.column.width);
}

#[test]
fn without_word_wrap_lines_stay_whole_and_scroll_sideways() {
    let text = format!("{}\nshort", "word ".repeat(3000));
    let mut h = Harness::new(&text, 0);
    h.settings.word_wrap = false;
    h.sync();
    let laid = h.view.slots[0].laid.as_ref().unwrap();
    assert!(laid.content.len() > 1);
    assert!(laid.content.iter().all(|block| block.rows.len() == 1));
    assert!(h.view.slots[0].height < 60.0);
    for cursor in [text.len() - 6, 9000, 0] {
        h.place(cursor);
        let caret = h.view.caret(&h.doc).unwrap();
        assert!(caret.x >= h.view.column.x && caret.x <= h.area.x + h.area.width);
        assert_eq!(
            h.view.hit(&h.doc, [caret.x, caret.y + 4.0]),
            cursor,
            "cursor {cursor}"
        );
    }
    h.view.vertical(&mut h.doc, 1, false);
    assert_eq!(h.doc.row(), 1);
    h.view.scroll_across(&mut h.doc, 1e9);
    assert_eq!(h.doc.scroll_x, h.view.overflow());
    h.settings.word_wrap = true;
    h.sync();
    assert_eq!(h.doc.scroll_x, 0.0);
}

#[test]
fn line_numbers_and_line_settings_apply() {
    let mut h = Harness::new("# a\n\nb c\nd", 5);
    let numbers = |h: &mut Harness| -> Vec<String> {
        h.commands()
            .into_iter()
            .filter_map(|command| match command {
                DisplayCommand::Text { text, .. } => Some(text),
                _ => None,
            })
            .collect()
    };
    assert!(numbers(&mut h).is_empty());
    let left = h.view.column.x;
    h.settings.line_numbers = true;
    h.sync();
    assert_eq!(numbers(&mut h), ["1", "2", "3", "4"]);
    assert!(h.view.column.x > left);
    assert!(h.view.in_gutter([h.area.x + 5.0, 60.0]));
    h.settings.relative_numbers = true;
    assert_eq!(numbers(&mut h), ["2", "1", "3", "1"]);
    let shapes = |h: &mut Harness, color| {
        h.commands()
            .into_iter()
            .filter(|command| {
                matches!(command, DisplayCommand::Shape { paint, .. } if paint.fill == Some(color))
            })
            .count()
    };
    let before = shapes(&mut h, PALETTE.surface);
    h.settings.highlight_line = true;
    assert_eq!(shapes(&mut h, PALETTE.surface), before + 1);
    let before = shapes(&mut h, PALETTE.muted);
    h.settings.show_whitespace = true;
    assert_eq!(shapes(&mut h, PALETTE.muted), before + 1);
}

#[test]
fn clicks_before_an_edit_is_laid_out_stay_inside_the_text() {
    let mut h = Harness::new("- [ ] task é\n\nlong enough line", 0);
    let caret = h.view.caret(&h.doc).unwrap();
    h.doc = Document::new("é\né");
    for y in 0..200 {
        for x in (0..800).step_by(7) {
            let point = [h.area.x + x as f32, caret.y + y as f32];
            let byte = h.view.hit(&h.doc, point);
            assert!(h.doc.text.is_char_boundary(byte));
            assert_eq!(h.view.check(&h.doc, point), None);
            h.view.link(&h.doc, point);
        }
    }
    h.view.caret(&h.doc);
}

#[test]
fn code_gains_colors_without_moving_or_coloring_other_text() {
    use crate::highlight::Role;
    let text = "let\n\n> ```rs\n> let x\n> ```\n\n```\nlet\n```\n";
    let mut h = Harness::new(text, 0);
    let blocks = h.view.code(&h.doc.text);
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0].grammar.name, "rust");
    let at = text.find("let x").unwrap();
    assert_eq!(blocks[0].ranges[0].start, at);
    let colored = |h: &mut Harness| -> Vec<String> {
        h.commands()
            .into_iter()
            .filter_map(|command| match command {
                DisplayCommand::RichText { spans, .. } => Some(spans),
                _ => None,
            })
            .flatten()
            .filter(|span| span.color == Some(PALETTE.syntax[0]))
            .map(|span| span.text)
            .collect()
    };
    assert!(colored(&mut h).is_empty());
    let heights: Vec<f32> = h.view.slots.iter().map(|slot| slot.height).collect();
    h.colors = [0..3, at..at + 3]
        .map(|range| Span {
            range,
            role: Role::Keyword,
        })
        .to_vec();
    h.sync();
    assert_eq!(colored(&mut h), ["let"]);
    assert!(h.view.slots.iter().map(|slot| slot.height).eq(heights));
}
