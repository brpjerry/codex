//! Covers the original starfield appearance, protected content, and composer eligibility.

use super::super::InputResult;
use super::*;
use crate::app_event_sender::AppEventSender;
use crate::bottom_pane::BottomPaneParams;
use crate::render::renderable::Renderable;
use crate::slash_command::SlashCommand;
use crate::terminal_palette::with_test_default_colors;
use crate::terminal_probe::DefaultColors;
use crate::tui::FrameRequester;
use crossterm::event::KeyCode;
use crossterm::event::KeyEvent;
use crossterm::event::KeyModifiers;
use pretty_assertions::assert_eq;
use pretty_assertions::assert_ne;
use ratatui::layout::Position;

use super::field::DOTS;

fn pane() -> BottomPane {
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    BottomPane::new(BottomPaneParams {
        app_event_tx: AppEventSender::new(tx),
        frame_requester: FrameRequester::test_dummy(),
        has_input_focus: true,
        enhanced_keys_supported: false,
        placeholder_text: "Ask Codex to do anything".into(),
        disable_paste_burst: true,
        animations_enabled: true,
        effects: Default::default(),
        skills: None,
    })
}

fn palette<T>(render: impl FnOnce() -> T) -> T {
    with_test_default_colors(
        DefaultColors {
            fg: (230, 216, 255),
            bg: (36, 27, 53),
        },
        render,
    )
}

fn draw(composer: &mut ChatComposer, width: u16, now: Instant) -> (Buffer, Rect) {
    let area = Rect::new(
        /*x*/ 0,
        /*y*/ 0,
        width,
        composer.desired_height(width),
    );
    let layout = composer.layout_with_options(area, Default::default());
    let enabled = std::mem::take(&mut composer.sparkle.enabled);
    let mut buffer = Buffer::empty(area);
    composer.render(area, &mut buffer);
    composer.sparkle.enabled = enabled;
    composer.render_sparkle_at(
        layout.composer,
        layout.textarea,
        composer.cursor_pos(area),
        now,
        &mut buffer,
    );
    (buffer, layout.textarea)
}

fn text(buffer: &Buffer) -> String {
    buffer
        .content
        .chunks(usize::from(buffer.area.width))
        .map(|row| {
            row.iter()
                .map(ratatui::buffer::Cell::symbol)
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn dots(buffer: &Buffer) -> Vec<(u16, u16, String)> {
    buffer
        .content
        .iter()
        .enumerate()
        .filter(|&(_, cell)| DOTS.contains(&cell.symbol()))
        .map(|(index, cell)| {
            let (x, y) = buffer.pos_of(index);
            (x, y, cell.symbol().to_string())
        })
        .collect()
}

fn key(pane: &mut BottomPane, key: KeyCode) -> InputResult {
    pane.handle_key_event(KeyEvent::new(key, KeyModifiers::NONE))
}

fn type_text(pane: &mut BottomPane, text: &str) {
    for ch in text.chars() {
        key(pane, KeyCode::Char(ch));
    }
}

// Bugs caught: 0, False positives: 0
#[test]
fn sparkle_matches_the_original_starfield_and_protects_the_placeholder_and_cursor() {
    palette(|| {
        let now = Instant::now();
        let mut snapshots = Vec::new();
        for width in [40, 80] {
            let mut pane = pane();
            let (plain, _) = draw(&mut pane.composer, width, now);
            let cursor = pane.composer.cursor_pos(plain.area);
            pane.set_astra_sparkle("gpt-6-astra", &toml::from_str("").unwrap());
            let (active, textarea) = draw(&mut pane.composer, width, now);
            assert_eq!(pane.composer.cursor_pos(active.area), cursor);
            let (later, _) = draw(
                &mut pane.composer,
                width,
                now + Duration::from_secs(/*secs*/ 2),
            );
            let protected = Rect::new(
                textarea.x,
                textarea.y,
                pane.composer.placeholder_text.width() as u16,
                /*height*/ 1,
            );
            let placeholder = |buffer: &Buffer| {
                (protected.x..protected.right())
                    .map(|x| buffer[(x, protected.y)].symbol())
                    .collect::<String>()
            };
            assert_eq!(placeholder(&active), placeholder(&plain));
            assert_eq!(placeholder(&later), placeholder(&plain));
            assert!(
                dots(&active)
                    .iter()
                    .chain(dots(&later).iter())
                    .all(|(x, y, _)| !protected.contains(Position::new(*x, *y))
                        && cursor != Some((*x, *y)))
            );
            if width == 80 {
                assert!(dots(&active).len() > 6);
                assert!(
                    dots(&active)
                        .iter()
                        .chain(dots(&later).iter())
                        .any(|(x, y, _)| *y == textarea.y && *x >= protected.right())
                );
            }
            let (typed, _) = {
                key(&mut pane, KeyCode::Char('x'));
                draw(&mut pane.composer, width, now)
            };
            assert_eq!(
                pane.composer.cursor_pos(active.area),
                cursor.map(|(x, y)| (x + 1, y))
            );
            assert!(!dots(&active).is_empty());
            assert!(!dots(&typed).is_empty());
            snapshots.push(format!(
                "{width} columns, cursor {cursor:?}\n{}\nfirst input:\n{}",
                text(&active),
                text(&typed)
            ));
        }
        insta::assert_snapshot!(snapshots.join("\n\n"));
    });
}

// Bugs caught: 0, False positives: 0
#[test]
fn sparkle_keeps_animating_around_drafts_and_during_work() {
    palette(|| {
        let mut pane = pane();
        let now = Instant::now();
        let width = 80;
        pane.set_astra_sparkle("gpt-6.3-astra", &toml::from_str("").unwrap());
        let (initial, _) = draw(&mut pane.composer, width, now);
        assert!(!dots(&initial).is_empty());

        let draft = format!("a{}b  ", " ".repeat(36));
        type_text(&mut pane, &draft);
        let later = now + Duration::from_secs(/*secs*/ 60);
        let (typed, textarea) = draw(&mut pane.composer, width, later);
        assert!(text(&typed).contains(draft.trim_end()));
        assert!(!dots(&typed).is_empty());
        assert_ne!(dots(&typed), dots(&initial));

        pane.composer.set_task_running(/*running*/ true);
        let mut saw_star_after_draft = false;
        for tick in 0..40 {
            let (buffer, _) = draw(&mut pane.composer, width, later + FRAME_TICK * tick);
            let cursor = pane.composer.cursor_pos(buffer.area).unwrap();
            assert_eq!(cursor, (textarea.x + draft.width() as u16, textarea.y));
            for (x, y, _) in dots(&buffer) {
                if y == textarea.y && x >= textarea.x {
                    assert!(x > cursor.0, "star inside draft or cursor at {x}");
                    saw_star_after_draft = true;
                }
            }
        }
        assert!(saw_star_after_draft);
        pane.composer.set_task_running(/*running*/ false);
        pane.on_ctrl_c();
        assert!(pane.composer.is_empty());
        assert!(!dots(&draw(&mut pane.composer, width, later).0).is_empty());
    });
}

// Bugs caught: 0, False positives: 0
#[test]
fn sparkle_preserves_wrapped_text_tabs_wide_glyphs_and_attachments() {
    palette(|| {
        let mut pane = pane();
        let now = Instant::now();
        pane.handle_paste(
            "中\t  first line  \nsecond line with enough words to wrap at forty columns".into(),
        );
        let settings = toml::from_str("").unwrap();
        for with_image in [false, true] {
            if with_image {
                pane.attach_images([crate::test_support::test_path_buf("/tmp/image.png")]);
            }
            pane.set_astra_sparkle("gpt-5.5", &settings);
            let (plain, textarea) = draw(&mut pane.composer, /*width*/ 40, now);
            assert!(textarea.height > 1);
            pane.set_astra_sparkle("astra", &settings);
            let (active, _) = draw(&mut pane.composer, /*width*/ 40, now);
            assert!(!dots(&active).is_empty());
            for y in textarea.y..textarea.bottom() {
                for x in textarea.x..textarea.right() {
                    assert_eq!(plain[(x, y)], active[(x, y)]);
                }
            }
        }
    });
}

// Bugs caught: 0, False positives: 0
#[test]
fn sparkle_pauses_for_popups_and_focus_loss_then_resumes() {
    palette(|| {
        let now = Instant::now();
        let mut pane = pane();
        pane.set_astra_sparkle("astra", &toml::from_str("").unwrap());
        let (requester, mut frames) = FrameRequester::test_channel();
        pane.composer.frame_requester = Some(requester);
        let visible = |pane: &mut BottomPane| {
            !dots(&draw(&mut pane.composer, /*width*/ 80, now).0).is_empty()
        };
        assert!(visible(&mut pane));
        assert!(frames.try_recv().is_ok());
        pane.set_sparkle_terminal_focus(/*focused*/ false);
        while frames.try_recv().is_ok() {}
        assert!(!visible(&mut pane));
        assert!(frames.try_recv().is_err());
        pane.set_sparkle_terminal_focus(/*focused*/ true);
        assert!(visible(&mut pane));
        key(&mut pane, KeyCode::Char('?'));
        assert!(!visible(&mut pane));
        key(&mut pane, KeyCode::Char('?'));
        assert!(visible(&mut pane));
        type_text(&mut pane, "/status");
        assert!(!visible(&mut pane));
        assert!(matches!(
            key(&mut pane, KeyCode::Enter),
            InputResult::Command(SlashCommand::Status)
        ));
        assert!(visible(&mut pane));
        pane.handle_key_event(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL));
        assert!(!visible(&mut pane));
        key(&mut pane, KeyCode::Esc);
        assert!(visible(&mut pane));
        pane.composer.set_input_enabled(/*enabled*/ false, None);
        assert!(!visible(&mut pane));
    });
}

// Bugs caught: 0, False positives: 0
#[test]
fn sparkle_follows_the_model_motion_preferences_and_terminal_palette() {
    let now = Instant::now();
    let mut pane = pane();
    let visible = |pane: &mut BottomPane| {
        !dots(&draw(&mut pane.composer, /*width*/ 80, now).0).is_empty()
    };
    for (model, config, expected) in [
        ("gpt-6-astra", "", true),
        ("gpt-6-astra", "effects.starfield = false", false),
        ("gpt-6-astra", "effects.shimmer = false", true),
        ("gpt-6-astra", "animations = false", false),
        ("gpt-6-sol", "", false),
        ("astral", "", false),
        ("global.openai.gpt-6.3-Astra", "", true),
    ] {
        pane.set_astra_sparkle(model, &toml::from_str(config).unwrap());
        assert_eq!(palette(|| visible(&mut pane)), expected, "{model} {config}");
    }
    assert!(!with_test_default_colors(None, || visible(&mut pane)));
    let colors = crate::terminal_palette::DefaultColors {
        fg: Some((230, 216, 255)),
        bg: (36, 27, 53),
    };
    assert!(!crate::terminal_palette::with_test_palette_for_level(
        Some(colors),
        StdoutColorLevel::Ansi256,
        || visible(&mut pane),
    ));
    assert!(palette(|| visible(&mut pane)));
}
