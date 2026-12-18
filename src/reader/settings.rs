use super::{
    config::{Config, ModelFamily, Profile, Provider},
    Reader, Request,
};
use crate::ui::widgets::render_modal;
use crossterm::event::KeyCode;
use ratatui::{
    style::Modifier,
    text::{Line, Span},
    Frame,
};

const OPENROUTER_CYCLE: [(ModelFamily, Profile); 4] = [
    (ModelFamily::Claude, Profile::Fast),
    (ModelFamily::Claude, Profile::Thorough),
    (ModelFamily::Mistral, Profile::Fast),
    (ModelFamily::Mistral, Profile::Thorough),
];

pub struct Settings {
    pub(super) opened: Option<std::time::Instant>,
    keys: [String; Provider::ALL.len()],
    draft: Config,
    cursor: usize,
    error: String,
    retry: bool,
}
impl Reader {
    pub fn edit_settings(&mut self) {
        let retry = self
            .active
            .and_then(|id| self.readings.get(&id))
            .is_some_and(|r| r.article.failed() || r.discussion.failed());
        self.settings = Some(Settings {
            opened: self.theme.motion.then(std::time::Instant::now),
            retry,
            keys: Provider::ALL.map(|provider| self.config.key_for(provider).to_owned()),
            draft: self.config.clone(),
            cursor: if self.needs_key_repair() {
                1
            } else if retry {
                5
            } else {
                2
            },
            error: self.settings_error.clone(),
        });
    }
    pub(super) fn settings_key(&mut self, key: KeyCode) {
        let Some(s) = self.settings.as_mut() else {
            return;
        };
        let rows = if s.retry { 6 } else { 5 };
        match key {
            KeyCode::Esc => {
                self.settings = None;
            }
            KeyCode::Tab | KeyCode::Down => s.cursor = (s.cursor + 1) % rows,
            KeyCode::BackTab | KeyCode::Up => s.cursor = (s.cursor + rows - 1) % rows,
            KeyCode::Backspace if s.cursor == 1 => {
                s.keys[s.draft.provider as usize].pop();
            }
            KeyCode::Delete if s.cursor == 1 => s.keys[s.draft.provider as usize].clear(),
            KeyCode::Char(c) if s.cursor == 1 && !c.is_control() => {
                s.keys[s.draft.provider as usize].push(c)
            }
            KeyCode::Char(' ') | KeyCode::Left | KeyCode::Right if s.cursor == 2 => {
                s.draft.automatic = !s.draft.automatic
            }
            KeyCode::Char(' ') | KeyCode::Left | KeyCode::Right if s.cursor == 3 => {
                if s.draft.provider == Provider::OpenRouter {
                    let index = OPENROUTER_CYCLE
                        .iter()
                        .position(|&pair| pair == (s.draft.openrouter_models, s.draft.profile))
                        .unwrap_or(0);
                    let step = if key == KeyCode::Left {
                        OPENROUTER_CYCLE.len() - 1
                    } else {
                        1
                    };
                    (s.draft.openrouter_models, s.draft.profile) =
                        OPENROUTER_CYCLE[(index + step) % OPENROUTER_CYCLE.len()];
                } else {
                    s.draft.profile = if s.draft.profile == Profile::Fast {
                        Profile::Thorough
                    } else {
                        Profile::Fast
                    };
                }
            }
            KeyCode::Char(' ') | KeyCode::Left | KeyCode::Right if s.cursor == 0 => {
                let step = if key == KeyCode::Left {
                    Provider::ALL.len() - 1
                } else {
                    1
                };
                s.draft.provider =
                    Provider::ALL[(s.draft.provider as usize + step) % Provider::ALL.len()];
            }
            KeyCode::Enter => {
                self.apply_settings();
            }
            _ => {}
        }
    }
    fn apply_settings(&mut self) {
        let Some(s) = self.settings.as_ref() else {
            return;
        };
        let refresh = s.cursor == 4;
        let retry = s.cursor == 5;
        let repair = s.cursor == 1;
        let requested = self
            .active
            .and_then(|id| self.readings.get(&id))
            .is_some_and(|r| r.article.requested() || r.discussion.requested());
        let model_changed = s.draft.profile != self.config.profile
            || (s.draft.provider == Provider::OpenRouter
                && s.draft.openrouter_models != self.config.openrouter_models);
        let apply_model = requested && (s.cursor == 3 || model_changed);
        let auto_disabled = self.config.automatic && !s.draft.automatic;
        let mut config = s.draft.clone();
        for provider in Provider::ALL {
            config.apply_key_edit(provider, &s.keys[provider as usize]);
        }
        let changed_key =
            config.provider != self.config.provider || config.key() != self.config.key();
        let result = self
            .config_path
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Set HOME or XDG_CONFIG_HOME to save settings"))
            .and_then(|path| config.save(path));
        if let Err(error) = result {
            self.settings.as_mut().unwrap().error = error.to_string();
            return;
        }
        let repaired = changed_key || (repair && self.auth_failed);
        self.config = config;
        self.settings = None;
        self.settings_error.clear();
        if auto_disabled {
            for reading in self.readings.values_mut() {
                reading.article.cancel_automatic_preparation();
                reading.discussion.cancel_automatic_preparation();
            }
        }
        if repaired {
            self.auth_failed = false;
            let model = self.config.model();
            let next = &mut self.next_attempt;
            for (id, reading) in self.readings.iter_mut() {
                let active = self.active == Some(*id);
                if changed_key {
                    reading.article.invalidate_pending(active, model, next);
                    reading.discussion.invalidate_pending(active, model, next);
                }
                if active {
                    reading.article.retry_auth_failure(model, next);
                    reading.discussion.retry_auth_failure(model, next);
                }
            }
        }
        if retry {
            self.request(Request::Retry);
        } else if refresh {
            self.request(Request::Refresh);
        } else if apply_model {
            self.request(Request::Generate);
        } else if self.config.automatic {
            self.request(Request::Automatic);
        } else {
            self.start_queued();
        }
    }
    pub(super) fn render_settings(&self, frame: &mut Frame) {
        if let Some(settings) = &self.settings {
            settings.render(frame, self.theme);
        }
    }
}

impl Settings {
    fn render(&self, frame: &mut Frame, theme: crate::theme::Theme) {
        let s = self;
        render_modal(frame, theme, s.opened, "Summary settings", |width, rows| {
            let width = width.min(64);
            let key = &s.keys[s.draft.provider as usize];
            let model = s.draft.model();
            let values = [
                ("Provider".to_owned(), s.draft.provider.label().to_owned()),
                (
                    format!("{} key", s.draft.provider.label()),
                    if key.is_empty() {
                        "paste a key".into()
                    } else {
                        "•".repeat(key.chars().count().min(20))
                    },
                ),
                (
                    "Summarize".into(),
                    if s.draft.automatic {
                        "On story open"
                    } else {
                        "On demand"
                    }
                    .into(),
                ),
                (
                    "Model".into(),
                    format!("{} · {}", model.profile.label(), model.name()),
                ),
            ];
            let mut lines = vec![
                Line::styled("Applies to this story and future summaries.", theme.dim),
                Line::raw(""),
            ];
            for (index, (label, value)) in values.into_iter().enumerate() {
                let value = if index == s.cursor && index != 1 {
                    format!("‹ {value} ›")
                } else {
                    value
                };
                lines.push(Line::from(vec![
                    Span::styled(format!("{label:22}"), theme.dim),
                    Span::styled(
                        value,
                        if index == 1 && key.is_empty() {
                            theme.dim.add_modifier(Modifier::ITALIC)
                        } else {
                            theme.fg
                        },
                    ),
                ]));
            }
            lines.push(Line::raw(""));
            lines.push(Line::styled("Refresh sources & summary", theme.fg));
            if s.retry {
                lines.push(Line::styled("Retry failed summary", theme.fg));
            }
            lines.push(Line::raw(""));
            let description: String = match s.cursor {
                1 if s.draft.provider == Provider::Mistral => {
                    "Mistral Studio or Vibe key · Delete clears · input is masked".into()
                }
                1 => "Type/paste key · Delete clears · input is masked".into(),
                2 if s.draft.automatic => {
                    "Opening a story requests summaries using your API credits.".into()
                }
                2 => "Press S in a story to summarize its article and discussion.".into(),
                3 => {
                    let detail = match model.profile {
                        Profile::Fast => "quick overview of the main insights",
                        Profile::Thorough => "broader coverage and useful qualifications",
                    };
                    let suffix = if s.draft.provider == Provider::OpenRouter {
                        " · Claude & Mistral 5"
                    } else {
                        ""
                    };
                    format!(
                        "{}: {} · {detail}{suffix}",
                        model.profile.label(),
                        model.name()
                    )
                }
                4 => "Fetch newer article and comments, then replace their summaries.".into(),
                5 => "Retry failed sections using available captures; keep successful summaries."
                    .into(),
                _ => "Provider for new requests. Completed summaries stay available.".into(),
            };
            lines.extend(
                textwrap::wrap(&description, usize::from(width).max(1))
                    .into_iter()
                    .map(|line| Line::styled(line.into_owned(), theme.dim)),
            );
            lines.push(Line::raw(""));
            let mut hints = crate::ui::widgets::hint_line(
                theme,
                &[
                    ("↑↓", "select"),
                    ("←→", "change"),
                    ("Enter", "apply"),
                    ("Esc", "cancel"),
                ],
                None,
                width + 4,
            );
            hints.spans.remove(0); // The modal supplies the two-column padding.
            lines.push(hints);
            if !s.error.is_empty() {
                lines.push(Line::styled(s.error.clone(), theme.error));
            }
            let selected = 2 + s.cursor + usize::from(s.cursor >= 4);
            let rows = usize::from(rows);
            let start = (selected + 1).saturating_sub(rows);
            (
                lines.into_iter().skip(start).take(rows).collect(),
                (rows > 0).then(|| selected - start),
            )
        });
    }
}

#[cfg(test)]
#[test]
fn settings_modal_styles_focus_padding_and_scrim() {
    use ratatui::{
        backend::TestBackend,
        style::{Color, Modifier},
        Terminal,
    };
    let theme = crate::theme::Theme::TRUE_DARK;
    let settings = Settings {
        opened: None,
        keys: Default::default(),
        draft: Config {
            automatic: true,
            ..Config::default()
        },
        cursor: 1,
        error: String::new(),
        retry: false,
    };
    let mut terminal = Terminal::new(TestBackend::new(100, 40)).unwrap();
    let frame = terminal
        .draw(|f| {
            let area = f.area();
            f.buffer_mut().set_style(area, theme.sel.patch(theme.link));
            f.buffer_mut()[(0, 0)].set_symbol("▎");
            settings.render(f, theme);
        })
        .unwrap();
    let buffer = frame.buffer;
    let corner = buffer
        .content
        .iter()
        .position(|c| c.symbol() == "╭")
        .unwrap();
    let (left, top) = (corner as u16 % 100, corner as u16 / 100);
    assert!(left >= 2 && top >= 1);
    assert_eq!(buffer[(left, top)].fg, theme.line.fg.unwrap());
    let right = (left..100)
        .find(|x| buffer[(*x, top)].symbol() == "╮")
        .unwrap();
    let bottom = (top + 1..40)
        .find(|y| buffer[(left, *y)].symbol() == "╰")
        .unwrap();
    for pos in [(right, top), (left, bottom), (right, bottom)] {
        assert_eq!(buffer[pos].fg, theme.line.fg.unwrap());
    }
    assert_eq!(buffer[(right, bottom)].symbol(), "╯");
    assert_eq!(buffer[(left + 2, top)].fg, theme.accent.fg.unwrap());
    assert!(buffer[(left + 2, top)].modifier.contains(Modifier::BOLD));
    let y = top + 5; // top padding, subtitle, blank, Provider, key
    assert!((left + 1..right).all(|x| buffer[(x, y)].bg == theme.sel.bg.unwrap()));
    assert_eq!(buffer[(left + 1, y)].symbol(), "▎");
    assert_eq!(buffer[(left + 1, y)].fg, theme.accent.fg.unwrap());
    let x = left + 3 + 22;
    let placeholder: String = (x..x + 11).map(|x| buffer[(x, y)].symbol()).collect();
    assert_eq!(placeholder, "paste a key");
    assert_eq!(buffer[(x, y)].fg, theme.dim.fg.unwrap());
    assert!(buffer[(x, y)].modifier.contains(Modifier::ITALIC));
    assert_eq!(
        buffer[(0, 0)].fg,
        theme.scrim.fg.unwrap(),
        "backdrop must use scrim foreground"
    );
    assert_eq!(
        buffer[(0, 0)].bg,
        Color::Reset,
        "backdrop must clear selection tint"
    );
    assert!(
        buffer
            .content
            .iter()
            .any(|c| c.symbol() == "▎" && c.fg == theme.scrim.fg.unwrap()),
        "selected comment glyphs must survive behind scrim"
    );
}

#[cfg(test)]
#[test]
fn small_settings_keeps_refresh_selected_and_visible() {
    use ratatui::{backend::TestBackend, Terminal};
    let theme = crate::theme::Theme::TRUE_DARK;
    let settings = Settings {
        opened: None,
        keys: Default::default(),
        draft: Config {
            automatic: true,
            ..Config::default()
        },
        cursor: 4,
        error: String::new(),
        retry: false,
    };
    let mut terminal = Terminal::new(TestBackend::new(40, 12)).unwrap();
    let frame = terminal.draw(|f| settings.render(f, theme)).unwrap();
    let y = (0..12)
        .find(|y| {
            let text: String = (0..40).map(|x| frame.buffer[(x, *y)].symbol()).collect();
            text.contains("Refresh sources & summary")
        })
        .expect("selected refresh row must be visible");
    let x = (0..40)
        .find(|x| frame.buffer[(*x, y)].symbol() == "▎")
        .unwrap();
    assert_eq!(frame.buffer[(x, y)].fg, theme.accent.fg.unwrap());
    assert_eq!(frame.buffer[(x + 2, y)].bg, theme.sel.bg.unwrap());
}
