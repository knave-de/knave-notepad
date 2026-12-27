//! Connects Notes to the `knave-app` window host.
use super::*;
use knave_app::{AppContext, Application};

impl Notes {
    /// Accept files forwarded by later invocations once the event loop runs.
    pub fn set_server(&mut self, server: ipc::Server) {
        self.server = Some(server);
    }

    /// Pass clipboard, close and redraw requests from the last callback to the host.
    fn finish(&mut self, ctx: &mut AppContext<'_>) -> AppResult {
        for effect in std::mem::take(&mut self.view.effects) {
            let result = match effect {
                Action::Copy(text) => ctx.clipboard_store(text),
                Action::RequestPaste(target) => match ctx.clipboard_load() {
                    Ok(text) => {
                        self.on_input(&Input::PasteTo { target, text })?;
                        Ok(())
                    }
                    Err(error) => Err(error),
                },
                _ => Ok(()),
            };
            if let Err(error) = result {
                self.clipboard_error(error.as_ref());
            }
        }
        if std::mem::take(&mut self.view.exit_requested) {
            ctx.close();
        }
        if self.drawn_generation != self.generation {
            // Other windows may show the same documents or Library.
            self.drawn_generation = self.generation;
            ctx.request_redraw_all();
        } else {
            ctx.request_redraw();
        }
        Ok(())
    }
}

impl Application for Notes {
    fn ready(&mut self, _text: &mut dyn TextMeasurer, ctx: &mut AppContext<'_>) -> AppResult {
        if self.incoming.is_none()
            && let Some(server) = &self.server
            && let Some(host) = ctx.wake_handle()
        {
            self.incoming = Some(server.receive(move || host.wake())?);
        }
        if let Some(host) = ctx.wake_handle() {
            self.start_highlighter(move || {
                host.wake();
            });
        }
        for path in self.opening.remove(&ctx.window().0).unwrap_or_default() {
            self.open_cli_file(&path)?;
        }
        self.resize(ctx.inner_size())?;
        self.finish(ctx)
    }

    fn activate_window(&mut self, window: WindowKey) -> AppResult {
        self.switch_window(window.0)
    }

    fn window_closed(&mut self, window: WindowKey) -> AppResult {
        self.forget_window(window.0);
        Ok(())
    }

    fn shutdown(&mut self) -> AppResult {
        // Stop accepting files while this process still holds the data lock.
        self.server = None;
        if let Some(recovery) = &self.recovery {
            recovery.end_session()?;
        }
        Ok(())
    }

    fn wake_at(&self) -> Option<Instant> {
        self.next_checkpoint()
    }

    fn wake(&mut self, _text: &mut dyn TextMeasurer, ctx: &mut AppContext<'_>) -> AppResult {
        if let Some(incoming) = &self.incoming {
            for paths in incoming.try_iter() {
                self.opening.insert(ctx.open_window().0, paths);
            }
        }
        if self.receive_colors()? {
            ctx.request_redraw_all();
        }
        let now = Instant::now();
        if self.next_checkpoint().is_some_and(|due| due <= now)
            && let Err(error) = self.checkpoint(now)
        {
            eprintln!("recovery: {error}");
        }
        self.finish(ctx)
    }

    /// Keep rendered text current, so the next event sees where it is.
    fn after_action(
        &mut self,
        text: &mut dyn TextMeasurer,
        _ctx: &mut AppContext<'_>,
    ) -> AppResult {
        self.layout_document(text);
        Ok(())
    }

    fn resized(&mut self, ctx: &mut AppContext<'_>) -> AppResult {
        self.resize(ctx.inner_size())?;
        self.finish(ctx)
    }

    fn modifiers_changed(&mut self, modifiers: KeyModifiers) {
        self.view.modifiers = modifiers;
    }

    fn scene(&mut self) -> &mut Scene {
        &mut self.view.scene
    }

    fn action(&mut self, action: Action, ctx: &mut AppContext<'_>) -> AppResult {
        self.on_action(action)?;
        self.finish(ctx)
    }

    fn shortcut(&mut self, event: &KeyEvent, ctx: &mut AppContext<'_>) -> AppResult<bool> {
        // Keys pressed during IME composition belong to the input method.
        if !event.pressed || self.view.composing || !self.on_key(event)? {
            return Ok(false);
        }
        self.finish(ctx)?;
        Ok(true)
    }

    fn input(&mut self, input: &Input, ctx: &mut AppContext<'_>) -> AppResult<bool> {
        match input {
            Input::Preedit(text) => self.view.composing = !text.is_empty(),
            Input::Text(_) | Input::FocusLost => self.view.composing = false,
            _ => {}
        }
        let consumed = self.on_input(input)?
            || match input {
                Input::Text(text) | Input::Paste(text) | Input::PasteTo { text, .. } => {
                    self.insert_text(text)?
                }
                _ => false,
            };
        if consumed {
            self.finish(ctx)?;
        }
        Ok(consumed)
    }

    fn paint(&mut self, commands: &mut Vec<DisplayCommand>, text: &mut dyn TextMeasurer) {
        self.paint_content(commands, text);
    }

    fn ime_cursor_area(&self) -> Option<Rect> {
        self.editor_ime_cursor()
    }

    fn close_requested(&mut self, ctx: &mut AppContext<'_>) -> AppResult<bool> {
        let close = self.request_close()?;
        self.finish(ctx)?;
        Ok(close)
    }

    fn clipboard_error(&mut self, error: &dyn std::error::Error) {
        self.view.message = Some(format!("Clipboard: {error}"));
        let _ = self.refresh_status();
    }
}
