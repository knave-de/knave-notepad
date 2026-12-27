//! Connects the live markdown view to documents, input, and storage.
use super::*;

/// Rendering reparses the document on every edit, so larger files open as plain text.
pub(super) const RENDER_LIMIT: usize = 1024 * 1024;

impl Notes {
    pub(super) fn active_type(&self) -> FileType {
        match self.view.active.as_ref() {
            Some(id) => self
                .files
                .get(id)
                .map_or(FileType::Markdown, |file| FileType::detect(&file.path)),
            None => FileType::Plain,
        }
    }

    /// Whether the active document can be shown as rendered markdown.
    pub(super) fn renderable(&self) -> bool {
        matches!(self.active_type(), FileType::Markdown | FileType::Mdx)
    }

    /// Whether the active document is shown as rendered markdown.
    pub(super) fn rendered(&self) -> bool {
        self.renderable()
            && self
                .current()
                .is_some_and(|tab| tab.rendered.unwrap_or(tab.doc.text.len() <= RENDER_LIMIT))
    }

    /// Whether size alone keeps the active document from being rendered.
    pub(super) fn oversized(&self) -> bool {
        self.renderable()
            && self
                .current()
                .is_some_and(|tab| tab.rendered.is_none() && tab.doc.text.len() > RENDER_LIMIT)
    }

    pub(super) fn toggle_rendered(&mut self) -> AppResult {
        let rendered = !self.rendered();
        if let Some(tab) = self.current_mut() {
            tab.rendered = Some(rendered);
            // Both views scroll by source line; only the offset within it differs.
            tab.doc.scroll_y = 0.0;
            tab.doc.scroll_x = 0.0;
            tab.doc.scroll_col = 0;
        }
        self.rebuild()?;
        self.changed()?;
        self.focus_editor()
    }

    /// Syntax recedes behind the text it formats.
    fn markdown_palette(&self) -> paint::Palette {
        let mut palette = paint::Palette::from_scene(&self.view.scene);
        if let Some(color) = self.view.scene.theme_color("--text-disabled") {
            palette.muted = color;
        }
        palette
    }

    pub(super) fn layout_markdown(&mut self, measure: &mut dyn TextMeasurer) -> bool {
        if self.view.page != Page::Editor || !self.rendered() {
            return false;
        }
        let Some(area) = self.view.scene.bounds(EDITOR) else {
            return false;
        };
        let palette = self.markdown_palette();
        let mdx = self.active_type() == FileType::Mdx;
        let Some(id) = self.view.active.as_ref() else {
            return false;
        };
        let Some(tab) = self.tabs.get_mut(id) else {
            return false;
        };
        let env = Env {
            id,
            mdx,
            area,
            settings: &self.settings,
            colors: &tab.colors.spans,
            palette,
            frozen: self.view.dragging,
        };
        self.view.live.sync(&mut tab.doc, env, measure);
        true
    }

    pub(super) fn paint_markdown(&mut self, list: &mut Vec<DisplayCommand>) {
        let palette = self.markdown_palette();
        if let Some(tab) = self.view.active.as_ref().and_then(|id| self.tabs.get(id)) {
            let block_cursor = tab.vim.as_ref().is_some_and(|vim| !vim.insert_mode());
            self.view.live.paint(
                list,
                &tab.doc,
                &self.settings,
                palette,
                (self.view.focused, block_cursor, &self.view.preedit),
            );
        }
    }

    pub(super) fn scroll_markdown(&mut self, fraction: f32) {
        if let Some(id) = &self.view.active
            && let Some(tab) = self.tabs.get_mut(id)
        {
            self.view.live.scroll_to(&mut tab.doc, fraction);
        }
    }

    /// Scroll sideways by a distance, or to where the scrollbar was dragged.
    pub(super) fn scroll_markdown_across(&mut self, delta: f32) {
        if let Some(id) = &self.view.active
            && let Some(tab) = self.tabs.get_mut(id)
        {
            self.view.live.scroll_across(&mut tab.doc, delta);
        }
    }
    pub(super) fn drag_markdown_across(&mut self, x: f32) {
        if let Some(id) = &self.view.active
            && let Some(tab) = self.tabs.get_mut(id)
        {
            self.view.live.scroll_across_to(&mut tab.doc, x);
        }
    }

    /// Move by visual rows. False when the source view should handle the motion.
    pub(super) fn markdown_vertical(&mut self, delta: isize, extend: bool) -> bool {
        if !self.rendered() {
            return false;
        }
        let Some(id) = &self.view.active else {
            return false;
        };
        let Some(tab) = self.tabs.get_mut(id) else {
            return false;
        };
        if !self.view.live.current(id, &tab.doc) {
            return false;
        }
        self.view.live.vertical(&mut tab.doc, delta, extend);
        true
    }

    pub(super) fn vim_screen_motion(&mut self, rows: isize) {
        let selection = self
            .current()
            .map(|tab| (tab.doc.cursor, tab.doc.anchor))
            .unwrap_or_default();
        let Some(tab) = self.current_mut() else {
            return;
        };
        let Some(vim) = &mut tab.vim else {
            return;
        };
        let leader = vim.leader(&tab.doc.text);
        // Placing the cursor would forget the column a run of motions is following.
        if tab.doc.cursor != leader {
            tab.doc.place(leader, false);
        }
        if !self.markdown_vertical(rows, false) {
            let metrics = self.view.metrics;
            let width = self.settings.tab_width as usize;
            if let Some(tab) = self.current_mut() {
                metrics.vertical(&mut tab.doc, rows, false, width);
            }
        }
        let Some(tab) = self
            .view
            .active
            .as_ref()
            .and_then(|id| self.tabs.get_mut(id))
        else {
            return;
        };
        let Some(vim) = &mut tab.vim else {
            return;
        };
        let doc = &mut tab.doc;
        // Outside Insert mode the cursor rests on a character, not after the last one.
        if !vim.insert_mode() && doc.cursor == doc.end(doc.row()) {
            let line = &doc.text[doc.start(doc.row())..doc.cursor];
            doc.cursor -= line.chars().next_back().map_or(0, char::len_utf8);
        }
        self.view.live.retarget(doc.cursor);
        vim.place(&doc.text, doc.cursor);
        let extended = selection.0 != selection.1;
        let (cursor, anchor) = vim.positions();
        if extended || cursor != anchor {
            (doc.cursor, doc.anchor) = (cursor, anchor);
        } else {
            doc.anchor = doc.cursor;
        }
    }

    /// Clicks on drawn controls: a checkbox toggles, and Ctrl+click follows a link.
    pub(super) fn press_markdown(&mut self, point: [f32; 2]) -> AppResult<bool> {
        let Some(tab) = self.current() else {
            return Ok(false);
        };
        if self.view.modifiers.control || self.view.modifiers.logo {
            let Some(target) = self.view.live.link(&tab.doc, point).map(str::to_owned) else {
                return Ok(false);
            };
            self.follow_link(&target)?;
            return Ok(true);
        }
        let Some((byte, done)) = self.view.live.check(&tab.doc, point) else {
            return Ok(false);
        };
        let doc = &mut self.current_mut().unwrap().doc;
        doc.break_group();
        doc.replace(byte..byte + 1, if done { " " } else { "x" });
        self.reset_vim_from_doc();
        self.changed()?;
        // The cursor may be elsewhere; keep the checkbox under the pointer.
        self.view.live.stay();
        Ok(true)
    }

    fn follow_link(&mut self, target: &str) -> AppResult {
        let result = match self.link_target(target) {
            Ok(Link::Web(url)) => open_url(&url).map_err(|error| error.to_string()),
            Ok(Link::File(path)) => self.open_file(&path).map_err(|error| error.to_string()),
            Err(error) => Err(error),
        };
        if let Err(error) = result {
            self.view.message = Some(format!("Could not open {target}: {error}"));
        }
        self.refresh_status()
    }

    /// Documents can come from anywhere, so only web and mail links leave the app.
    pub(super) fn link_target(&self, target: &str) -> Result<Link, String> {
        let lower = target.to_ascii_lowercase();
        if ["http://", "https://", "mailto:"]
            .iter()
            .any(|scheme| lower.starts_with(scheme))
        {
            return Ok(Link::Web(target.to_owned()));
        }
        let path = target.split(['#', '?']).next().unwrap_or_default();
        if path.is_empty() {
            return Err("links to headings are not supported yet".into());
        }
        if path
            .split_once(':')
            .is_some_and(|(scheme, _)| scheme.chars().all(|c| c.is_ascii_alphanumeric()))
        {
            return Err("this kind of link is not supported".into());
        }
        let path = PathBuf::from(decode(path));
        let path = if path.is_absolute() {
            path
        } else {
            self.view
                .active
                .as_ref()
                .and_then(|id| self.files.get(id))
                .and_then(|file| file.path.parent())
                .ok_or("notes in the Library have no folder for relative links")?
                .join(path)
        };
        // Opening a missing path would start a new file.
        if path.is_file() {
            Ok(Link::File(path))
        } else {
            Err("file not found".into())
        }
    }
}

#[derive(Debug, PartialEq)]
pub(super) enum Link {
    Web(String),
    File(PathBuf),
}

/// Percent-decoding, leaving malformed escapes as they are.
fn decode(path: &str) -> String {
    let bytes = path.as_bytes();
    let mut result = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let escape = (bytes[index] == b'%')
            .then(|| path.get(index + 1..index + 3))
            .flatten()
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        result.push(escape.unwrap_or(bytes[index]));
        index += if escape.is_some() { 3 } else { 1 };
    }
    String::from_utf8(result).unwrap_or_else(|_| path.to_owned())
}

fn open_url(url: &str) -> std::io::Result<()> {
    let mut child = std::process::Command::new("xdg-open")
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    // Reap the launcher without blocking the window.
    std::thread::spawn(move || child.wait());
    Ok(())
}
