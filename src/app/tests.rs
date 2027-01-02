use super::*;
fn app() -> (tempfile::TempDir, Notes) {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open(dir.path().join("data"), dir.path().join("config")).unwrap();
    let app = Notes::new(storage).unwrap();
    (dir, app)
}
const CONTROL: KeyModifiers = KeyModifiers {
    shift: false,
    control: true,
    alt: false,
    logo: false,
};
const SHIFT: KeyModifiers = KeyModifiers {
    shift: true,
    control: false,
    alt: false,
    logo: false,
};
const NONE: KeyModifiers = KeyModifiers {
    shift: false,
    control: false,
    alt: false,
    logo: false,
};
fn key(app: &mut Notes, key: Key, modifiers: KeyModifiers) {
    assert!(
        app.on_key(&KeyEvent::new(key, true, false, modifiers))
            .unwrap()
    );
}
/// Press a character key the way the host reports it: a lowercase key plus typed text.
fn press(app: &mut Notes, text: &str, modifiers: KeyModifiers) -> AppResult<bool> {
    let key = Key::char(text.chars().next().unwrap());
    app.on_key(&KeyEvent::new(key, true, false, modifiers).text(text))
}
fn shortcut(app: &mut Notes, key: &str) {
    assert!(press(app, key, CONTROL).unwrap());
}
#[test]
fn overview_sort_dropdown_selects_stable_date_and_title_ordering() {
    let (_dir, mut app) = app();
    app.book.notes = vec![
        Note {
            id: "b".into(),
            text: "Beta".into(),
            updated: 2,
            created: 2,
            keep_empty: false,
            indexed_title: None,
            name: None,
        },
        Note {
            id: "a".into(),
            text: "alpha".into(),
            updated: 2,
            created: 1,
            keep_empty: false,
            indexed_title: None,
            name: None,
        },
        Note {
            id: "c".into(),
            text: "Gamma".into(),
            updated: 3,
            created: 3,
            keep_empty: false,
            indexed_title: None,
            name: None,
        },
    ];
    app.rebuild().unwrap();
    assert!(matches!(
        app.view.scene.widget(ElementId(56)),
        Some(Widget::Dropdown {
            selected: Some(1),
            ..
        })
    ));
    assert_eq!(app.view.results, ["c", "a", "b"]);

    app.on_action(Action::Selected(ElementId(56), 3)).unwrap();
    assert!(matches!(
        app.view.scene.widget(ElementId(56)),
        Some(Widget::Dropdown {
            selected: Some(3),
            ..
        })
    ));
    assert_eq!(app.view.results, ["a", "b", "c"]);
    app.on_action(Action::Selected(ElementId(56), 2)).unwrap();
    assert_eq!(app.view.results, ["c", "b", "a"]);
    app.on_action(Action::Selected(ElementId(56), 1)).unwrap();
    assert_eq!(app.view.results, ["c", "a", "b"]);
}
#[test]
fn actual_editor_hooks_indentation_selection_undo_and_restart() {
    let (dir, mut app) = app();
    app.create().unwrap();
    app.insert_text("fn main() {").unwrap();
    key(&mut app, Key::Enter, NONE);
    key(&mut app, Key::Tab, NONE);
    app.insert_text("hello").unwrap();
    key(&mut app, Key::Enter, NONE);
    app.insert_text("world").unwrap();
    assert_eq!(
        app.current().unwrap().doc.text,
        "fn main() {\n    hello\n    world"
    );
    key(&mut app, Key::Home, NONE);
    key(&mut app, Key::End, SHIFT);
    assert_eq!(app.current().unwrap().doc.selected(), "world");
    shortcut(&mut app, "x");
    assert_eq!(std::mem::take(&mut app.view.effects).len(), 1);
    assert!(app.current().unwrap().doc.text.ends_with("\n    "));
    shortcut(&mut app, "z");
    assert!(app.current().unwrap().doc.text.ends_with("world"));
    shortcut(&mut app, "y");
    assert!(app.current().unwrap().doc.text.ends_with("\n    "));
    app.on_input(&Input::PasteTo {
        target: EDITOR,
        text: "replaced\r\n    next".into(),
    })
    .unwrap();
    assert!(
        app.current()
            .unwrap()
            .doc
            .text
            .ends_with("replaced\n    next")
    );
    let first = app.view.active.clone().unwrap();
    app.create().unwrap();
    app.insert_text("second").unwrap();
    app.open(first.clone()).unwrap();
    assert!(app.current().unwrap().doc.text.starts_with("fn main"));
    app.on_action(Action::Activated(ElementId(2))).unwrap();
    app.on_action(Action::TextChanged(SEARCH, "replaced".into()))
        .unwrap();
    assert_eq!(app.view.results, vec![first]);
    app.on_action(Action::Activated(ElementId(5))).unwrap();
    assert!(!app.settings.word_wrap);
    for id in [42, 44, 57, 63] {
        app.on_action(Action::Toggled(ElementId(id), true)).unwrap();
    }
    app.on_action(Action::Activated(ElementId(54))).unwrap();
    assert!(app.save_error.is_none());
    drop(app);
    let storage = Storage::open(dir.path().join("data"), dir.path().join("config")).unwrap();
    let app = Notes::new(storage).unwrap();
    assert_eq!(app.book.notes.len(), 2);
    assert_eq!(app.book.tabs.len(), 2);
    assert!(app.settings.relative_numbers);
    assert!(app.settings.show_whitespace);
    assert!(app.settings.word_wrap);
    assert_eq!(app.settings.tab_width, 5);
}
#[test]
fn modal_insert_newlines_indentation_and_undo_share_one_history() {
    let (_, mut app) = app();
    app.settings.vim = true;
    app.create().unwrap();
    for c in ["i", "h", "i"] {
        press(&mut app, c, NONE).unwrap();
    }
    key(&mut app, Key::Enter, NONE);
    key(&mut app, Key::Tab, NONE);
    press(&mut app, "x", NONE).unwrap();
    assert_eq!(app.current().unwrap().doc.text, "hi\n    x");
    key(&mut app, Key::Escape, NONE);
    press(&mut app, "u", NONE).unwrap();
    assert_eq!(app.current().unwrap().doc.text, "");
    press(&mut app, "r", CONTROL).unwrap();
    assert_eq!(app.current().unwrap().doc.text, "hi\n    x");
}
#[test]
fn tabs_close_without_deleting_and_cycle_restores_cursor() {
    let (_, mut app) = app();
    app.create().unwrap();
    app.insert_text("first").unwrap();
    let id = app.view.active.clone().unwrap();
    app.create().unwrap();
    app.insert_text("second").unwrap();
    app.switch_tab(-1).unwrap();
    assert_eq!(app.view.active.as_ref(), Some(&id));
    assert_eq!(app.current().unwrap().doc.cursor, 5);
    app.close(&id).unwrap();
    assert_eq!(app.book.notes.len(), 2);
    assert_eq!(app.book.tabs.len(), 1);
}
#[test]
fn save_failure_keeps_editor_and_blocks_close_until_retry() {
    let (dir, mut app) = app();
    app.create().unwrap();
    let temp = dir.path().join("data/library.json.tmp");
    std::fs::create_dir(&temp).unwrap();
    app.insert_text("still here").unwrap();
    assert!(!app.request_close().unwrap());
    assert_eq!(app.current().unwrap().doc.text, "still here");
    std::fs::remove_dir(temp).unwrap();
    assert!(app.request_close().unwrap());
    assert_eq!(app.storage.load().unwrap().0.notes[0].text, "still here");
}
#[test]
fn find_replace_and_large_document_use_the_full_buffer() {
    let (_, mut app) = app();
    app.create().unwrap();
    let text = "line\n".repeat(10_000) + "needle";
    app.insert_text(&text).unwrap();
    assert_eq!(app.current().unwrap().doc.lines(), 10_001);
    app.view.find_query = "needle".into();
    app.find(false).unwrap();
    assert_eq!(app.current().unwrap().doc.selected(), "needle");
    app.view.replacement = "thread".into();
    app.on_action(Action::Activated(ElementId(77))).unwrap();
    assert!(app.book.notes[0].text.ends_with("thread"));
}
struct Measure;
impl TextMeasurer for Measure {
    fn measure(&mut self, text: &str, style: &knave_ui::TextStyle, _: f32) -> TextLayout {
        TextLayout {
            size: [
                text.chars().count() as f32 * style.font_size * 0.6,
                style.line_height,
            ],
            carets: vec![],
        }
    }
    fn measure_spans(
        &mut self,
        spans: &[knave_ui::TextSpan],
        style: &knave_ui::TextStyle,
        width: f32,
    ) -> TextLayout {
        self.measure(
            &spans.iter().map(|s| s.text.as_str()).collect::<String>(),
            style,
            width,
        )
    }
}
#[test]
fn renderer_virtualizes_document_and_relative_gutter_tracks_cursor() {
    let (_, mut app) = app();
    app.create().unwrap();
    app.insert_text(&"text\n".repeat(10_000)).unwrap();
    app.toggle_rendered().unwrap();
    app.settings.relative_numbers = true;
    app.current_mut().unwrap().doc.place(50, false);
    app.current_mut().unwrap().doc.scroll_row = 8;
    let mut measure = Measure;
    let mut list = app
        .view
        .scene
        .display_list([1000.0, 720.0], &mut measure)
        .clone();
    let base = list.commands.len();
    app.paint_content(&mut list.commands, &mut measure);
    assert!(list.commands.len() - base < 300);
    assert!(app.view.metrics.area.height > 500.0);
    let numbers = list
        .commands
        .iter()
        .skip(base)
        .filter_map(|c| {
            if let knave_ui::DisplayCommand::Text { text, style, .. } = c {
                (style.align == TextAlign::End).then_some(text.as_str())
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(&numbers[..5], &["2", "1", "11", "1", "2"]);
}

#[test]
fn modal_registers_cross_tabs_and_dot_repeats_edits() {
    let (_, mut app) = app();
    app.settings.vim = true;
    app.create().unwrap();
    press(&mut app, "i", NONE).unwrap();
    app.insert_text("first line").unwrap();
    key(&mut app, Key::Escape, NONE);
    for c in ["y", "y"] {
        press(&mut app, c, NONE).unwrap();
    }
    app.create().unwrap();
    press(&mut app, "p", NONE).unwrap();
    assert!(app.current().unwrap().doc.text.contains("first line"));
    press(&mut app, "x", NONE).unwrap();
    let before = app.current().unwrap().doc.text.len();
    press(&mut app, ".", NONE).unwrap();
    assert!(app.current().unwrap().doc.text.len() < before);
}
#[test]
fn only_unnamed_vim_yanks_copy_to_the_desktop() {
    let (_, mut app) = app();
    app.settings.vim = true;
    app.create().unwrap();
    let keys = |app: &mut Notes, keys: &str| {
        for c in keys.chars() {
            assert!(press(app, &c.to_string(), NONE).unwrap());
        }
    };
    keys(&mut app, "i");
    app.insert_text("first line").unwrap();
    key(&mut app, Key::Escape, NONE);

    for (command, expected) in [
        ("0yy", Some("first line\n")),
        ("yy", Some("first line\n")),
        ("yi(", None),
        ("vlly", Some("fir")),
        ("\"ayy", None),
        ("\"_yy", None),
        ("dw", None),
        ("P", None),
        ("cw", None),
    ] {
        keys(&mut app, command);
        let effects = std::mem::take(&mut app.view.effects);
        match expected {
            Some(expected) => assert!(
                matches!(
                    effects.as_slice(),
                    [Action::Copy(text)] if text == expected
                ),
                "{command}: {effects:?}"
            ),
            None => assert!(effects.is_empty(), "{command}: {effects:?}"),
        }
    }
    assert_eq!(app.current().unwrap().doc.text, "first");
}

#[test]
fn modal_command_bar_sets_persistent_editor_preferences() {
    let (_, mut app) = app();
    app.settings.vim = true;
    app.create().unwrap();
    press(&mut app, ":", NONE).unwrap();
    assert!(app.view.command_open);
    app.on_action(Action::TextChanged(
        ElementId(80),
        "set rnu noexpandtab ts=8".into(),
    ))
    .unwrap();
    app.on_action(Action::Submitted(ElementId(80), String::new()))
        .unwrap();
    assert!(app.settings.relative_numbers);
    assert!(!app.settings.spaces);
    assert_eq!(app.settings.tab_width, 8);
    assert!(app.view.focused);
    assert!(!app.view.command_open);
}
#[test]
fn mouse_selection_and_scrollbars_operate_on_the_editor_viewport() {
    let (_, mut app) = app();
    app.create().unwrap();
    app.insert_text(&("x".repeat(240) + "\n" + &"row\n".repeat(100)))
        .unwrap();
    app.toggle_rendered().unwrap();
    app.current_mut().unwrap().doc.place(0, false);
    app.current_mut().unwrap().doc.scroll_row = 0;
    app.current_mut().unwrap().doc.scroll_col = 0;
    let mut measure = Measure;
    let mut list = app
        .view
        .scene
        .display_list([1000.0, 720.0], &mut measure)
        .clone();
    app.paint_content(&mut list.commands, &mut measure);
    let m = app.view.metrics;
    let p = [m.area.x + m.gutter + 8.0, m.area.y + 8.0];
    app.on_input(&Input::PointerDown(p)).unwrap();
    app.on_input(&Input::PointerMove([p[0] + m.cell * 4.0, p[1]]))
        .unwrap();
    app.on_input(&Input::PointerUp(p)).unwrap();
    assert_eq!(app.current().unwrap().doc.selected(), "xxxx");
    app.view.modifiers = SHIFT;
    app.view.modifiers = NONE;
    app.view.last_click = None; // A separate click, outside the double-click gesture.
    app.on_input(&Input::PointerDown(p)).unwrap();
    app.on_input(&Input::PointerUp(p)).unwrap();
    assert!(app.current().unwrap().doc.selection().is_empty());
    app.on_input(&Input::PointerDown([
        m.area.x + 300.0,
        m.area.y + m.area.height - 5.0,
    ]))
    .unwrap();
    app.on_input(&Input::PointerMove([
        m.area.x + 700.0,
        m.area.y + m.area.height - 5.0,
    ]))
    .unwrap();
    app.on_input(&Input::PointerUp(p)).unwrap();
    assert!(app.current().unwrap().doc.scroll_col > 0);
    app.on_input(&Input::PointerDown([
        m.area.x + m.area.width - 4.0,
        m.area.y + 100.0,
    ]))
    .unwrap();
    app.on_input(&Input::PointerMove([
        m.area.x + m.area.width - 4.0,
        m.area.y + 400.0,
    ]))
    .unwrap();
    app.on_input(&Input::PointerUp(p)).unwrap();
    assert!(app.current().unwrap().doc.scroll_row > 0);
}
#[test]
fn continuous_tab_strip_reorders_and_closes_with_pointer_input() {
    let (_, mut app) = app();
    for _ in 0..8 {
        app.create().unwrap();
        app.insert_text("note").unwrap();
    }
    let first = app.book.tabs[0].clone();
    app.open(first.clone()).unwrap();
    let mut measure = Measure;
    let mut list = app
        .view
        .scene
        .display_list([640.0, 480.0], &mut measure)
        .clone();
    app.paint_content(&mut list.commands, &mut measure);
    assert_eq!(app.view.tab_hits.len(), 8);
    let p = [
        app.view.tab_hits[0].rect.x + 40.0,
        app.view.tab_hits[0].rect.y + 15.0,
    ];
    let target = [app.view.tab_hits[1].rect.x + 40.0, p[1]];
    app.on_input(&Input::PointerDown(p)).unwrap();
    app.on_input(&Input::PointerMove(target)).unwrap();
    app.on_input(&Input::PointerUp(target)).unwrap();
    assert_eq!(app.book.tabs[1], first);
    let mut list = app
        .view
        .scene
        .display_list([640.0, 480.0], &mut measure)
        .clone();
    app.paint_content(&mut list.commands, &mut measure);
    let close = app.view.tab_hits[1].close;
    app.on_input(&Input::PointerDown([close.x + 8.0, close.y + 8.0]))
        .unwrap();
    assert_eq!(app.book.tabs.len(), 7);
    assert_eq!(app.book.notes.len(), 8);
}

#[test]
fn custom_surfaces_follow_theme_and_keep_user_colors_after_rebuild() {
    let (_dir, mut app) = app();
    app.view.scene.set_theme(Theme::Light).unwrap();
    let light = paint::Palette::from_scene(&app.view.scene);
    app.view.scene.set_theme(Theme::Dark).unwrap();
    let dark = paint::Palette::from_scene(&app.view.scene);
    assert_ne!(light.bg, dark.bg);
    assert_ne!(light.fg, dark.fg);
    app.view
        .scene
        .set_theme_stylesheets(
            Theme::Light,
            "",
            ":root { --text: #123456; --accent: #654321; --surface-selected: #abcdef; }",
        )
        .unwrap();
    app.create().unwrap();
    let palette = paint::Palette::from_scene(&app.view.scene);
    assert_eq!(palette.fg, knave_ui::Color::rgba(0x12, 0x34, 0x56, 255));
    assert_eq!(palette.accent, knave_ui::Color::rgba(0x65, 0x43, 0x21, 255));
    assert_eq!(
        palette.selected,
        knave_ui::Color::rgba(0xab, 0xcd, 0xef, 255)
    );
}

#[test]
fn library_menu_renames_and_deletes_the_selected_note() {
    let (dir, mut app) = app();
    app.create().unwrap();
    let first = app.view.active.clone().unwrap();
    app.insert_text("Keep this text").unwrap();
    app.on_action(Action::Activated(ElementId(2))).unwrap();
    app.on_action(Action::Selected(ElementId(2000), 1)).unwrap();
    assert_eq!(app.view.rename_note.as_deref(), Some(first.as_str()));
    app.on_action(Action::TextChanged(ElementId(86), "Renamed note".into()))
        .unwrap();
    app.on_action(Action::Activated(ElementId(87))).unwrap();
    assert_eq!(app.book.notes[0].title(), "Renamed note");
    assert_eq!(app.book.notes[0].text, "Keep this text");
    app.delete_note(&first).unwrap();
    assert!(app.book.notes.is_empty());
    assert!(app.book.tabs.is_empty());
    assert!(app.tabs.is_empty());
    drop(app);
    let storage = Storage::open(dir.path().join("data"), dir.path().join("config")).unwrap();
    assert!(Notes::new(storage).unwrap().book.notes.is_empty());
}

#[test]
fn library_and_settings_rows_align_at_small_window_size() {
    let (_, mut app) = app();
    app.create().unwrap();
    app.insert_text("note").unwrap();
    app.on_action(Action::Activated(ElementId(2))).unwrap();
    app.resize([640.0, 480.0]).unwrap();
    let mut measure = Measure;
    app.view.scene.display_list([640.0, 480.0], &mut measure);
    let search = app.view.scene.bounds(SEARCH).unwrap();
    let label = app.view.scene.bounds(ElementId(33)).unwrap();
    assert!((search.y + search.height / 2.0 - label.y - label.height / 2.0).abs() < 1.0);
    let sort_label = app.view.scene.bounds(ElementId(54)).unwrap();
    let sort_dropdown = app.view.scene.bounds(ElementId(56)).unwrap();
    assert!((sort_dropdown.width - 180.0).abs() < 0.1);
    assert!((sort_dropdown.x - sort_label.x - sort_label.width - 6.0).abs() < 1.0);
    assert!(sort_dropdown.x + sort_dropdown.width <= 620.0);
    assert!(sort_label.x >= search.x + search.width);
    assert_eq!(
        app.view
            .scene
            .computed_style(ElementId(56))
            .unwrap()
            .style
            .text
            .align,
        TextAlign::Start
    );
    let normal = app.view.scene.computed_style(ElementId(1000)).unwrap();
    let hover = app
        .view
        .scene
        .computed_style_for(ElementId(1000), InteractionState::default().hovered(true))
        .unwrap();
    assert_ne!(normal.style.background, hover.style.background);
    app.on_action(Action::Activated(ElementId(5))).unwrap();
    app.view.scene.display_list([640.0, 480.0], &mut measure);
    let minus = app.view.scene.bounds(ElementId(46)).unwrap();
    let plus = app.view.scene.bounds(ElementId(48)).unwrap();
    let value = app.view.scene.bounds(ElementId(8041)).unwrap();
    assert_eq!(minus.y, plus.y);
    assert!((minus.y + minus.height / 2.0 - value.y - value.height / 2.0).abs() < 1.0);
    assert!(plus.x + plus.width <= 640.0);
}

#[test]
fn delete_menu_confirms_in_app_and_cancel_preserves_note() {
    let (_, mut app) = app();
    app.create().unwrap();
    let id = app.view.active.clone().unwrap();
    app.insert_text("hello").unwrap();
    app.on_action(Action::Activated(ElementId(2))).unwrap();
    app.on_action(Action::Selected(ElementId(2000), 3)).unwrap();
    assert_eq!(app.view.pending_delete.as_deref(), Some(id.as_str()));
    assert_eq!(app.book.notes.len(), 1);
    assert!(app.view.scene.widget(ElementId(91)).is_some());
    app.on_action(Action::Activated(ElementId(92))).unwrap();
    assert!(app.view.pending_delete.is_none());
    assert_eq!(app.book.notes.len(), 1);
    app.on_action(Action::Selected(ElementId(2000), 3)).unwrap();
    app.on_action(Action::Activated(ElementId(91))).unwrap();
    assert!(app.view.pending_delete.is_none());
    assert!(app.book.notes.is_empty());
    assert!(app.book.tabs.is_empty());
}

#[test]
fn empty_notes_are_temporary_but_spaces_are_saved() {
    let (_dir, mut app) = app();
    app.create().unwrap();
    assert_eq!(app.book.notes[0].title(), "Untitled note");
    assert!(app.storage.load().unwrap().0.notes.is_empty());
    app.on_action(Action::Activated(ElementId(2))).unwrap();
    assert!(app.book.notes.is_empty());
    app.create().unwrap();
    app.insert_text(" ").unwrap();
    assert_eq!(app.storage.load().unwrap().0.notes[0].text, " ");
    app.current_mut().unwrap().doc.select_all();
    key(&mut app, Key::Backspace, NONE);
    assert!(app.storage.load().unwrap().0.notes.is_empty());
    app.on_action(Action::Activated(ElementId(2))).unwrap();
    assert!(app.book.notes.is_empty());
}

#[test]
fn library_toggle_returns_to_open_note_and_delete_uses_modal() {
    let (_, mut app) = app();
    app.create().unwrap();
    app.insert_text("Keep this note").unwrap();
    let active = app.view.active.clone();
    app.on_action(Action::Activated(ElementId(2))).unwrap();
    assert!(app.view.page == Page::Overview);
    app.on_action(Action::Activated(ElementId(2))).unwrap();
    assert!(app.view.page == Page::Editor);
    assert_eq!(app.view.active, active);
    app.on_action(Action::Activated(ElementId(2))).unwrap();
    app.on_action(Action::Selected(ElementId(2000), 3)).unwrap();
    assert!(app.view.pending_delete.is_some());
    assert!(matches!(
        app.view.scene.widget(ElementId(89)),
        Some(Widget::Popup { modal: true })
    ));
    app.on_action(Action::PopupClosed(ElementId(89))).unwrap();
    assert!(app.view.pending_delete.is_none());
    assert_eq!(app.book.notes.len(), 1);
}

#[test]
fn rename_modal_cancels_without_changes_and_saves_name() {
    let (_, mut app) = app();
    app.create().unwrap();
    app.insert_text("Original").unwrap();
    app.on_action(Action::Activated(ElementId(2))).unwrap();
    app.on_action(Action::Selected(ElementId(2000), 1)).unwrap();
    assert!(matches!(
        app.view.scene.widget(ElementId(84)),
        Some(Widget::Popup { modal: true })
    ));
    app.on_action(Action::TextChanged(ElementId(86), "Discarded".into()))
        .unwrap();
    app.on_action(Action::PopupClosed(ElementId(84))).unwrap();
    assert!(app.view.rename_note.is_none());
    assert_eq!(app.book.notes[0].title(), "Original");
    app.on_action(Action::Selected(ElementId(2000), 1)).unwrap();
    app.on_action(Action::TextChanged(ElementId(86), "Renamed".into()))
        .unwrap();
    app.on_action(Action::Activated(ElementId(87))).unwrap();
    assert!(app.view.rename_note.is_none());
    assert_eq!(app.book.notes[0].title(), "Renamed");
}

#[test]
fn settings_back_restores_editor_and_keeps_empty_draft_history() {
    let (_dir, mut app) = app();
    app.create().unwrap();
    app.insert_text("draft").unwrap();
    shortcut(&mut app, "z");
    let active = app.view.active.clone();
    assert!(app.current().unwrap().doc.text.is_empty());
    app.on_action(Action::Activated(ElementId(5))).unwrap();
    app.on_action(Action::Activated(ElementId(5))).unwrap();
    assert_eq!(app.view.active, active);
    assert!(
        matches!(app.view.scene.widget(ElementId(2)), Some(Widget::Button(label)) if label == "Back")
    );
    app.on_action(Action::Activated(ElementId(2))).unwrap();
    assert!(app.view.page == Page::Editor);
    assert!(app.view.focused);
    assert_eq!(app.view.active, active);
    shortcut(&mut app, "y");
    assert_eq!(app.current().unwrap().doc.text, "draft");
    app.current_mut().unwrap().doc.cursor = 3;
    app.current_mut().unwrap().doc.anchor = 1;
    app.current_mut().unwrap().doc.scroll_row = 7;
    app.current_mut().unwrap().doc.scroll_col = 2;
    app.on_action(Action::Activated(ElementId(5))).unwrap();
    key(&mut app, Key::Escape, NONE);
    let doc = &app.current().unwrap().doc;
    assert_eq!(
        (doc.cursor, doc.anchor, doc.scroll_row, doc.scroll_col),
        (3, 1, 7, 2)
    );
}

#[test]
fn settings_back_returns_to_filtered_library_with_an_active_note() {
    let (_dir, mut app) = app();
    app.create().unwrap();
    app.insert_text("keep this note").unwrap();
    app.on_action(Action::Activated(ElementId(2))).unwrap();
    app.on_action(Action::TextChanged(SEARCH, "keep".into()))
        .unwrap();
    app.view.overview_sort = OverviewSort::TitleAscending;
    let results = app.view.results.clone();
    app.on_action(Action::Activated(ElementId(5))).unwrap();
    app.on_action(Action::Activated(ElementId(2))).unwrap();
    assert!(app.view.page == Page::Overview);
    assert_eq!(app.view.query, "keep");
    assert!(app.view.overview_sort == OverviewSort::TitleAscending);
    assert_eq!(app.view.results, results);
}

#[test]
fn word_wrap_renders_long_line_as_multiple_rows_without_changing_text() {
    let (_, mut app) = app();
    app.create().unwrap();
    let text = "hello world ".repeat(30);
    app.insert_text(&text).unwrap();
    app.on_action(Action::Toggled(ElementId(63), true)).unwrap();
    app.toggle_rendered().unwrap();
    app.current_mut().unwrap().doc.place(0, false);
    let mut measure = Measure;
    let mut list = app
        .view
        .scene
        .display_list([400.0, 480.0], &mut measure)
        .clone();
    app.paint_content(&mut list.commands, &mut measure);
    let rows: Vec<_> = list
        .commands
        .iter()
        .filter_map(|command| match command {
            knave_ui::DisplayCommand::Text { bounds, text, .. } if text.starts_with("hello ") => {
                Some(bounds.y)
            }
            _ => None,
        })
        .collect();
    assert!(rows.len() > 1);
    assert!(rows.windows(2).all(|pair| pair[1] > pair[0]));
    assert_eq!(app.current().unwrap().doc.text, text);
    assert_eq!(app.current().unwrap().doc.scroll_col, 0);
}

#[test]
fn filesystem_edits_save_explicitly_and_library_membership_is_metadata() {
    let (dir, mut app) = app();
    let path = dir.path().join("README.md");
    std::fs::write(&path, b"first\r\nsecond").unwrap();
    app.open_file(&path).unwrap();
    assert_eq!(app.current().unwrap().doc.text, "first\nsecond");
    assert!(app.book.notes.is_empty());
    assert!(app.book.files.is_empty());

    app.insert_text("edited ").unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"first\r\nsecond");
    app.bookmark_file(&app.view.active.clone().unwrap())
        .unwrap();
    assert_eq!(app.storage.load().unwrap().0.files[0].path, path);
    assert_eq!(std::fs::read(&path).unwrap(), b"first\r\nsecond");

    assert!(app.save_current().unwrap());
    assert_eq!(std::fs::read(&path).unwrap(), b"edited first\r\nsecond");
    app.bookmark_file(&app.view.active.clone().unwrap())
        .unwrap();
    assert!(app.storage.load().unwrap().0.files.is_empty());
    assert_eq!(std::fs::read(&path).unwrap(), b"edited first\r\nsecond");
}

#[test]
fn linked_aliases_share_one_document_and_each_window_keeps_its_view() {
    let (dir, mut app) = app();
    let path = dir.path().join("source.txt");
    let alias = dir.path().join("alias.txt");
    std::fs::write(&path, "alpha\nbeta").unwrap();
    std::os::unix::fs::symlink(&path, &alias).unwrap();
    app.open_file(&path).unwrap();
    let first = app.view.active.clone().unwrap();
    let doc = &mut app.current_mut().unwrap().doc;
    doc.place(6, false);
    doc.place(10, true);
    doc.scroll_row = 1;

    app.switch_window(1).unwrap();
    app.open_file(&alias).unwrap();
    assert_eq!(app.view.active.as_deref(), Some(first.as_str()));
    assert_eq!(app.current().unwrap().doc.cursor, 0);
    app.insert_text("🙂\n").unwrap();
    assert!(app.request_close().unwrap());

    app.switch_window(0).unwrap();
    app.forget_window(1);
    let doc = &app.current().unwrap().doc;
    assert_eq!(doc.text, "🙂\nalpha\nbeta");
    assert_eq!((doc.anchor, doc.cursor, doc.scroll_row), (11, 15, 2));
    assert_eq!(app.files.len(), 1);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "alpha\nbeta");
    app.close(&first).unwrap();
    assert!(matches!(app.view.file_prompt, Some(FilePrompt::Close(_))));
    app.on_action(Action::Activated(ElementId(103))).unwrap();
    assert!(app.files.is_empty());
}

#[test]
fn recovery_checkpoints_never_write_original_and_conflict_prompts_preserve_edits() {
    let (dir, mut app) = app();
    let path = dir.path().join("source");
    let state = dir.path().join("state");
    std::fs::write(&path, "original").unwrap();
    app.set_recovery(Recovery::new(&state).unwrap()).unwrap();
    app.open_file(&path).unwrap();
    app.insert_text("draft ").unwrap();
    app.checkpoint(Instant::now() + Duration::from_secs(1))
        .unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "original");
    drop(app);

    std::fs::write(&path, "disk changes").unwrap();
    let storage = Storage::open(dir.path().join("data"), dir.path().join("config")).unwrap();
    let mut app = Notes::new(storage).unwrap();
    app.set_recovery(Recovery::new(&state).unwrap()).unwrap();
    app.on_action(Action::Activated(ElementId(106))).unwrap();
    assert_eq!(app.current().unwrap().doc.text, "draft original");
    assert!(!app.save_current().unwrap());
    assert!(matches!(
        app.view.file_prompt,
        Some(FilePrompt::Conflict(_))
    ));
    app.on_action(Action::Activated(ElementId(105))).unwrap();
    assert_eq!(app.current().unwrap().doc.text, "draft original");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "disk changes");
    assert_eq!(Recovery::new(&state).unwrap().pending().unwrap().len(), 1);

    assert!(!app.save_current().unwrap());
    app.on_action(Action::Activated(ElementId(103))).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "draft original");
    assert!(Recovery::new(&state).unwrap().pending().unwrap().is_empty());
}

#[test]
fn new_files_are_created_only_on_save_and_do_not_overwrite_a_racing_creator() {
    let (dir, mut app) = app();
    let path = dir.path().join("new-file");
    app.open_file(&path).unwrap();
    app.insert_text("new content").unwrap();
    assert!(!path.exists());
    assert!(app.save_current().unwrap());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "new content");

    let race = dir.path().join("race");
    app.open_file(&race).unwrap();
    app.insert_text("in memory").unwrap();
    std::fs::write(&race, "on disk").unwrap();
    assert!(!app.save_current().unwrap());
    assert!(matches!(
        app.view.file_prompt,
        Some(FilePrompt::Conflict(_))
    ));
    assert_eq!(std::fs::read_to_string(&race).unwrap(), "on disk");
}

#[test]
fn window_close_groups_dirty_files_and_explicit_discard_clears_checkpoints() {
    let (dir, mut app) = app();
    let state = dir.path().join("state");
    app.set_recovery(Recovery::new(&state).unwrap()).unwrap();
    for name in ["first.txt", "second.txt"] {
        let path = dir.path().join(name);
        std::fs::write(&path, "unchanged").unwrap();
        app.open_file(&path).unwrap();
        app.insert_text("draft ").unwrap();
    }
    app.checkpoint(Instant::now() + Duration::from_secs(1))
        .unwrap();
    assert_eq!(Recovery::new(&state).unwrap().pending().unwrap().len(), 2);
    assert!(!app.request_close().unwrap());
    assert!(
        matches!(app.view.file_prompt, Some(FilePrompt::CloseWindow(ref ids)) if ids.len() == 2)
    );
    app.on_action(Action::Activated(ElementId(105))).unwrap();
    assert_eq!(app.files.len(), 2);
    assert!(!std::mem::take(&mut app.view.exit_requested));
    assert!(!app.request_close().unwrap());
    app.on_action(Action::Activated(ElementId(103))).unwrap();
    assert!(std::mem::take(&mut app.view.exit_requested));
    assert!(Recovery::new(&state).unwrap().pending().unwrap().is_empty());
    for name in ["first.txt", "second.txt"] {
        assert_eq!(
            std::fs::read_to_string(dir.path().join(name)).unwrap(),
            "unchanged"
        );
    }
}

fn draw(app: &mut Notes) -> knave_ui::DisplayList {
    let mut measure = crate::live::tests::Grid { measured: 0 };
    let mut list = app
        .view
        .scene
        .display_list([1000.0, 720.0], &mut measure)
        .clone();
    app.paint_content(&mut list.commands, &mut measure);
    list
}
fn rich_lines(list: &knave_ui::DisplayList) -> Vec<String> {
    list.commands
        .iter()
        .filter_map(|command| match command {
            knave_ui::DisplayCommand::RichText { spans, .. } => {
                Some(spans.iter().map(|span| span.text.as_str()).collect())
            }
            _ => None,
        })
        .collect()
}

#[test]
fn notes_and_markdown_files_render_while_other_files_stay_plain() {
    let (dir, mut app) = app();
    app.create().unwrap();
    app.insert_text("# Title\n\n**bold**\n").unwrap();
    assert_eq!(rich_lines(&draw(&mut app)), ["Title", "bold"]);
    assert_eq!(app.book.notes[0].text, "# Title\n\n**bold**\n");

    app.on_action(Action::Selected(ElementId(16), 3)).unwrap();
    assert!(rich_lines(&draw(&mut app)).is_empty());
    assert!(app.view.focused);
    app.on_action(Action::Selected(ElementId(16), 3)).unwrap();
    assert_eq!(rich_lines(&draw(&mut app)), ["Title", "bold"]);

    for (name, rendered) in [("a.md", true), ("b.mdx", true), ("c.rs", false)] {
        let path = dir.path().join(name);
        std::fs::write(&path, "x\n# Title").unwrap();
        app.open_file(&path).unwrap();
        assert_eq!(app.renderable(), rendered, "{name}");
        assert_eq!(!rich_lines(&draw(&mut app)).is_empty(), rendered, "{name}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "x\n# Title");
    }
}

#[test]
fn oversized_markdown_opens_plain_with_a_reason_and_can_be_rendered() {
    let (dir, mut app) = app();
    let path = dir.path().join("large.md");
    std::fs::write(&path, "text **bold**\n".repeat(80_000)).unwrap();
    app.open_file(&path).unwrap();
    assert!(!app.rendered());
    assert!(app.status().contains("Plain text: large file"));
    app.toggle_rendered().unwrap();
    assert!(app.rendered());
    assert!(!app.status().contains("large file"));
    assert!(rich_lines(&draw(&mut app)).contains(&"text bold".to_owned()));
}

#[test]
fn clicking_a_checkbox_changes_the_source_and_can_be_undone() {
    for vim in [false, true] {
        let (_dir, mut app) = app();
        app.create().unwrap();
        let text = "- [ ] buy milk\n\nend";
        app.insert_text(text).unwrap();
        app.on_action(Action::Toggled(ElementId(42), vim)).unwrap();
        draw(&mut app);
        let area = app.view.scene.bounds(EDITOR).unwrap();
        let find = |app: &Notes| {
            (0..area.width as i32)
                .map(|x| [area.x + x as f32, area.y + 32.0])
                .find(|p| {
                    app.view
                        .live
                        .check(&app.current().unwrap().doc, *p)
                        .is_some()
                })
                .unwrap()
        };
        let point = find(&app);
        app.on_input(&Input::PointerDown(point)).unwrap();
        app.on_input(&Input::PointerUp(point)).unwrap();
        assert_eq!(app.current().unwrap().doc.text, "- [x] buy milk\n\nend");
        assert_eq!(app.current().unwrap().doc.cursor, text.len());
        assert_eq!(app.book.notes[0].text, "- [x] buy milk\n\nend");
        if vim {
            press(&mut app, "u", NONE).unwrap();
        } else {
            shortcut(&mut app, "z");
        }
        assert_eq!(app.current().unwrap().doc.text, text, "vim {vim}");
    }
}

#[test]
fn line_numbers_and_word_wrap_apply_to_rendered_notes() {
    let (_dir, mut app) = app();
    app.settings.line_numbers = true;
    app.settings.word_wrap = false;
    app.create().unwrap();
    app.insert_text(&("# Title\n".to_owned() + &"word ".repeat(300) + "\nlast"))
        .unwrap();
    app.current_mut().unwrap().doc.place(0, false);
    draw(&mut app);
    assert_eq!(app.current().unwrap().doc.scroll_x, 0.0);
    let area = app.view.scene.bounds(EDITOR).unwrap();
    let position = [area.x + 200.0, area.y + 100.0];
    let scroll = |app: &mut Notes, delta| {
        app.on_input(&Input::Scroll { position, delta }).unwrap();
        draw(app);
        app.current().unwrap().doc.scroll_x
    };
    assert_eq!(scroll(&mut app, [120.0, 0.0]), 120.0);
    // Clicking a number selects its line, whatever is scrolled under it.
    let point = [area.x + 6.0, area.y + 30.0];
    app.on_input(&Input::PointerDown(point)).unwrap();
    app.on_input(&Input::PointerUp(point)).unwrap();
    assert_eq!(app.current().unwrap().doc.selection(), 0..8);
    app.settings.word_wrap = true;
    draw(&mut app);
    assert_eq!(app.current().unwrap().doc.scroll_x, 0.0);
    assert_eq!(scroll(&mut app, [120.0, 0.0]), 0.0);
}

#[test]
fn arrows_and_vim_screen_motions_follow_wrapped_rows() {
    let (_dir, mut app) = app();
    app.settings.word_wrap = true;
    app.create().unwrap();
    app.insert_text(&("word ".repeat(100) + "\nlast")).unwrap();
    app.current_mut().unwrap().doc.place(0, false);
    draw(&mut app);
    key(&mut app, Key::Down, NONE);
    let down = app.current().unwrap().doc.cursor;
    assert!(down > 0 && app.current().unwrap().doc.row() == 0);
    key(&mut app, Key::Up, NONE);
    assert_eq!(app.current().unwrap().doc.cursor, 0);

    app.on_action(Action::Toggled(ElementId(42), true)).unwrap();
    app.on_action(Action::Activated(ElementId(5))).unwrap();
    app.on_action(Action::Activated(ElementId(2))).unwrap();
    draw(&mut app);
    let type_keys = |app: &mut Notes, keys: &str| {
        for c in keys.chars() {
            press(app, &c.to_string(), NONE).unwrap();
            draw(app);
        }
        (
            app.current().unwrap().doc.row(),
            app.current().unwrap().doc.cursor,
        )
    };
    assert_eq!(type_keys(&mut app, "gj"), (0, down));
    let (_, twice) = type_keys(&mut app, "gj");
    assert!(twice > down);
    assert_eq!(type_keys(&mut app, "2gk"), (0, 0));
    assert_eq!(type_keys(&mut app, "j").0, 1);
    assert_eq!(type_keys(&mut app, "k"), (0, 0));
    type_keys(&mut app, "vgj");
    let doc = &app.current().unwrap().doc;
    assert_eq!((doc.anchor, doc.cursor), (0, down + 1));
    type_keys(&mut app, "d");
    assert!(app.current().unwrap().doc.text.starts_with("ord "));
}

#[test]
fn links_only_reach_the_web_or_existing_files() {
    use super::markdown::Link;
    let (dir, mut app) = app();
    let path = dir.path().join("index.md");
    std::fs::write(&path, "x").unwrap();
    std::fs::write(dir.path().join("other page.md"), "y").unwrap();
    app.open_file(&path).unwrap();
    assert_eq!(
        app.link_target("https://example.com/a?b#c"),
        Ok(Link::Web("https://example.com/a?b#c".into()))
    );
    assert_eq!(
        app.link_target("other%20page.md#part"),
        Ok(Link::File(dir.path().join("other page.md")))
    );
    for target in [
        "missing.md",
        "#heading",
        "file:///etc/passwd",
        "javascript:alert(1)",
        "",
    ] {
        assert!(app.link_target(target).is_err(), "{target}");
    }
    app.create().unwrap();
    assert!(app.link_target("index.md").is_err());
}

#[test]
fn host_routes_keys_text_clipboard_and_composition() {
    use knave_app::{AppContext, Application};
    let (_dir, mut app) = app();
    let mut ctx = AppContext::headless([1000.0, 720.0], 1.0);
    app.create().unwrap();
    // A printable key is left for the text event that follows it.
    let a = KeyEvent::new(Key::char('a'), true, false, NONE).text("a");
    assert!(!app.shortcut(&a, &mut ctx).unwrap());
    let input = Input::Key {
        key: a.key,
        pressed: true,
        repeat: false,
        modifiers: NONE,
    };
    assert!(app.input(&input, &mut ctx).unwrap());
    assert!(app.input(&Input::Text("a".into()), &mut ctx).unwrap());
    assert_eq!(app.current().unwrap().doc.text, "a");

    // Composition keeps keys away from the document until it commits.
    assert!(app.input(&Input::Preedit("é".into()), &mut ctx).unwrap());
    let backspace = KeyEvent::new(Key::Backspace, true, false, NONE);
    assert!(!app.shortcut(&backspace, &mut ctx).unwrap());
    assert!(app.input(&Input::Text("é".into()), &mut ctx).unwrap());
    assert_eq!(app.current().unwrap().doc.text, "aé");
    let release = KeyEvent::new(Key::Backspace, false, false, NONE);
    assert!(!app.shortcut(&release, &mut ctx).unwrap());

    let control = |c: char| KeyEvent::new(Key::char(c), true, false, CONTROL).text(c.to_string());
    for c in ['a', 'x'] {
        assert!(app.shortcut(&control(c), &mut ctx).unwrap());
    }
    assert_eq!(app.current().unwrap().doc.text, "");
    assert_eq!(ctx.clipboard_load().unwrap(), "aé");
    for _ in 0..2 {
        assert!(app.shortcut(&control('v'), &mut ctx).unwrap());
    }
    assert_eq!(app.current().unwrap().doc.text, "aéaé");
}

#[test]
fn vim_ctrl_v_pastes_in_insert_mode_and_stays_visual_block_in_normal_mode() {
    use knave_app::{AppContext, Application};
    let (_dir, mut app) = app();
    let mut ctx = AppContext::headless([1000.0, 720.0], 1.0);
    app.settings.vim = true;
    app.create().unwrap();
    ctx.clipboard_store("dictated".into()).unwrap();

    // In Normal mode, Ctrl+V still belongs to Vim (Visual Block mode).
    let ctrl_v = KeyEvent::new(Key::char('v'), true, false, CONTROL).text("v");
    assert!(app.shortcut(&ctrl_v, &mut ctx).unwrap());
    assert_eq!(
        app.current().unwrap().vim.as_ref().unwrap().mode(),
        modalkit::env::vim::VimMode::Visual
    );
    assert_eq!(app.current().unwrap().doc.text, "");

    // Leave Visual mode, enter Insert mode, and verify Ctrl+V pastes from clipboard.
    assert!(
        app.shortcut(&KeyEvent::new(Key::Escape, true, false, NONE), &mut ctx)
            .unwrap()
    );
    assert!(
        app.shortcut(
            &KeyEvent::new(Key::char('i'), true, false, NONE).text("i"),
            &mut ctx
        )
        .unwrap()
    );
    assert!(app.shortcut(&ctrl_v, &mut ctx).unwrap());
    assert_eq!(app.current().unwrap().doc.text, "dictated");
    assert!(app.current().unwrap().vim.as_ref().unwrap().insert_mode());
}

#[test]
fn forwarded_files_open_in_their_own_window() {
    use knave_app::{AppContext, Application};
    let (dir, mut app) = app();
    let mut ctx = AppContext::headless([1000.0, 720.0], 1.0);
    let path = dir.path().join("source");
    std::fs::write(&path, "text").unwrap();
    let (send, receive) = std::sync::mpsc::channel();
    app.incoming = Some(receive);
    send.send(vec![path.clone()]).unwrap();
    app.wake(&mut Measure, &mut ctx).unwrap();
    assert!(
        app.files.is_empty(),
        "opened by the new window, not this one"
    );
    assert_eq!(app.opening, HashMap::from([(1, vec![path])]));
    assert_eq!(ctx.open_window(), WindowKey(2));
}

#[test]
fn switching_between_unchanged_windows_does_not_redraw_them() {
    let (dir, mut app) = app();
    let path = dir.path().join("source");
    std::fs::write(&path, "text").unwrap();
    app.open_file(&path).unwrap();
    app.switch_window(1).unwrap();
    app.open_file(&path).unwrap();
    let draw = |app: &mut Notes| {
        app.view.scene.display_list([1000.0, 720.0], &mut Measure);
        assert!(!app.view.scene.needs_frame());
    };
    for window in [0, 1] {
        app.switch_window(window).unwrap();
        draw(&mut app);
    }
    for window in [0, 1, 0] {
        app.switch_window(window).unwrap();
        assert!(!app.view.scene.needs_frame(), "window {window}");
    }

    // An edit to the shared document still reaches the other window.
    app.focus_editor().unwrap();
    app.insert_text("new ").unwrap();
    app.switch_window(1).unwrap();
    assert!(app.view.scene.needs_frame());
}

#[test]
fn code_files_are_drawn_with_colors_once_they_are_ready() {
    use crate::highlight::{Role, Span};
    let (dir, mut app) = app();
    let path = dir.path().join("a.rs");
    std::fs::write(&path, "\tlet é = 1;\nx\n").unwrap();
    app.open_file(&path).unwrap();
    assert!(rich_lines(&draw(&mut app)).is_empty());
    app.current_mut().unwrap().colors.spans = vec![Span {
        range: 1..4,
        role: Role::Keyword,
    }];
    // Only colored lines need spans, and tabs keep their width.
    assert_eq!(rich_lines(&draw(&mut app)), ["    let é = 1;"]);
    // Text in front of the color pushes it along.
    app.current_mut().unwrap().doc.place(0, false);
    app.insert_text("ab").unwrap();
    draw(&mut app);
    assert_eq!(app.current().unwrap().colors.spans[0].range, 3..6);
}

#[test]
fn downloading_colors_is_a_setting_and_shows_in_the_status_bar() {
    let (_dir, mut app) = app();
    assert!(app.settings.download_grammars);
    app.on_action(Action::Toggled(ElementId(64), false))
        .unwrap();
    assert!(!app.settings.download_grammars);
    app.create().unwrap();
    app.downloading = vec!["Rust", "Go"];
    assert!(app.status().contains("Downloading colors for Rust, Go…"));
}

#[path = "render_tests.rs"]
mod render_tests;
