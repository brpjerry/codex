//! Animate the Astra composer while it is visible, independently of the task and draft.
//! Only eligible frames start the clock or request another redraw.

use std::cell::OnceCell;
use std::time::Duration;
use std::time::Instant;

use codex_config::types::Tui;
use ratatui::buffer::Buffer;
use ratatui::layout::Margin;
use ratatui::layout::Rect;
use unicode_width::UnicodeWidthStr;

use super::ChatComposer;
use super::FooterMode;
use crate::bottom_pane::BottomPane;
use crate::terminal_palette::StdoutColorLevel;
use crate::terminal_palette::default_fg;
use crate::terminal_palette::effective_stdout_color_level;

#[path = "sparkle_field.rs"]
mod field;

const FRAME_TICK: Duration = Duration::from_millis(/*millis*/ 150);

pub(super) struct Sparkle {
    enabled: bool,
    started: OnceCell<Instant>,
    terminal_focused: bool,
}

impl Default for Sparkle {
    fn default() -> Self {
        Self {
            enabled: false,
            started: OnceCell::new(),
            terminal_focused: true,
        }
    }
}

impl BottomPane {
    pub(crate) fn is_sparkle_model(model: &str) -> bool {
        model
            .split(|ch: char| !ch.is_alphanumeric() && ch != '_')
            .any(|part| part.eq_ignore_ascii_case("astra"))
    }

    pub(crate) fn set_astra_sparkle(&mut self, model: &str, settings: &Tui) {
        let enabled =
            settings.animations && settings.effects.starfield && Self::is_sparkle_model(model);
        if self.composer.sparkle.enabled != enabled {
            self.composer.sparkle.enabled = enabled;
            self.composer.sparkle.started.take();
            self.request_redraw();
        }
    }

    pub(crate) fn set_sparkle_terminal_focus(&mut self, focused: bool) {
        let sparkle = &mut self.composer.sparkle;
        if sparkle.terminal_focused == focused {
            return;
        }
        sparkle.terminal_focused = focused;
        // Focus gain already draws. Focus loss needs a frame when stars may need clearing.
        if !focused && sparkle.started.get().is_some() {
            self.request_redraw();
        }
    }
}

impl ChatComposer {
    pub(super) fn render_sparkle(
        &self,
        area: Rect,
        textarea: Rect,
        cursor: Option<(u16, u16)>,
        buf: &mut Buffer,
    ) {
        self.render_sparkle_at(area, textarea, cursor, Instant::now(), buf);
    }

    fn render_sparkle_at(
        &self,
        area: Rect,
        textarea: Rect,
        cursor: Option<(u16, u16)>,
        now: Instant,
        buf: &mut Buffer,
    ) {
        if !self.sparkle.enabled
            || !self.has_focus
            || !self.sparkle.terminal_focused
            || !self.draft.input_enabled
            || self.blocks_direct_input
            || self.voice_strip.is_some()
            || self.popup_active()
            || matches!(self.footer_mode(), FooterMode::ShortcutOverlay(_))
            || area.height < 3
            || textarea.is_empty()
            || effective_stdout_color_level() != StdoutColorLevel::TrueColor
        {
            return;
        }
        let Some(foreground) = default_fg() else {
            return;
        };
        let started = *self.sparkle.started.get_or_init(|| now);
        // Protect whitespace too, including spaces in drafts and attachment labels.
        let protected = if !self.attachments.is_empty() {
            area.inner(Margin::new(/*horizontal*/ 0, /*vertical*/ 1))
        } else if self.draft.preview_started.is_some() {
            textarea
        } else if self.draft.textarea.is_empty() {
            Rect::new(
                textarea.x,
                textarea.y,
                self.placeholder_text
                    .width()
                    .min(usize::from(textarea.width)) as u16,
                /*height*/ 1,
            )
        } else {
            Rect {
                width: self
                    .draft
                    .textarea
                    .visible_text_width(textarea, *self.draft.textarea_state.borrow()),
                ..textarea
            }
        };
        field::render_stars(
            area,
            cursor,
            protected,
            now.saturating_duration_since(started),
            foreground,
            buf,
        );
        if let Some(requester) = &self.frame_requester {
            requester.schedule_frame_in(FRAME_TICK);
        }
    }
}

#[cfg(test)]
#[path = "sparkle_tests.rs"]
mod tests;
