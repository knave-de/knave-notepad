//! Connects code colors to documents, the status bar, and settings.
use super::*;
use crate::highlight::{self, Block, Highlighter, Reply};

impl Notes {
    /// Keep downloaded grammars in `dir`. Without one, code stays plain.
    pub fn set_grammars(&mut self, dir: PathBuf) {
        self.grammars = Some(dir);
    }

    pub(super) fn start_highlighter(&mut self, wake: impl Fn() + Send + 'static) {
        if self.highlighter.is_none()
            && let Some(dir) = &self.grammars
        {
            let download = self.settings.download_grammars;
            self.highlighter = Some(Highlighter::new(dir.clone(), download, wake));
        }
    }

    /// Lay out the active document with colors for its current text. True when it is
    /// rendered markdown.
    pub(super) fn layout_document(&mut self, measure: &mut dyn TextMeasurer) -> bool {
        if self.view.page != Page::Editor {
            return false;
        }
        if let Some(tab) = self.current_mut() {
            tab.colors.follow(&tab.doc.text);
        }
        let rendered = self.layout_markdown(measure);
        self.request_colors(rendered);
        rendered
    }

    fn request_colors(&mut self, rendered: bool) {
        let kind = self.active_type();
        let Some(worker) = &self.highlighter else {
            return;
        };
        let Some(id) = &self.view.active else {
            return;
        };
        let Some(tab) = self.tabs.get_mut(id) else {
            return;
        };
        if tab.colored != kind {
            tab.colored = kind;
            tab.colors.refresh();
        }
        let text = &tab.doc.text;
        match kind {
            FileType::Code(name) => {
                let block = || {
                    let grammar = highlight::grammar(name)?;
                    Some(Block {
                        grammar,
                        ranges: std::iter::once(0..text.len()).collect(),
                    })
                };
                tab.colors
                    .request(id, || block().into_iter().collect(), worker);
            }
            FileType::Markdown | FileType::Mdx if rendered => {
                let live = &self.view.live;
                tab.colors.request(id, || live.code(text), worker);
            }
            // Markdown source keeps the colors it had while rendered.
            _ => {}
        }
    }

    /// Take finished work from the highlighter. True when something visible changed.
    pub(super) fn receive_colors(&mut self) -> AppResult<bool> {
        let Some(highlighter) = &self.highlighter else {
            return Ok(false);
        };
        let replies: Vec<_> = highlighter.replies.try_iter().collect();
        let mut changed = false;
        let mut status = false;
        for reply in replies {
            match reply {
                Reply::Colored { id, version, spans } => {
                    if let Some(tab) = self.tabs.get_mut(&id) {
                        changed |= tab.colors.receive(version, spans);
                    }
                    continue;
                }
                Reply::Downloading(title) => self.downloading.push(title),
                Reply::Downloaded(title) => self.downloading.retain(|other| *other != title),
                Reply::Failed(title, error) => {
                    self.downloading.retain(|other| *other != title);
                    self.view.message = Some(format!("No colors for {title} code: {error}"));
                }
            }
            status = true;
        }
        if status {
            self.refresh_status()?;
        }
        Ok(changed || status)
    }

    pub(super) fn set_download_grammars(&mut self, download: bool) {
        self.settings.download_grammars = download;
        if let Some(highlighter) = &self.highlighter {
            highlighter.set_download(download);
        }
    }

    /// What the status bar says while a language is new.
    pub(super) fn download_status(&self) -> String {
        if self.downloading.is_empty() {
            return String::new();
        }
        format!(
            "    Downloading colors for {}…",
            self.downloading.join(", ")
        )
    }
}
