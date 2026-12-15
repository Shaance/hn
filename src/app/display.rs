//! Terminal preferences and last positions. No story text, saved items or provider keys.
use super::{App, FeedPosition, StoryType};
use crate::{reader::saved::state_root, ui::widgets::render_modal};
use crossterm::event::KeyCode;
use ratatui::{
    text::{Line, Span},
    Frame,
};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, fs, io, path::Path};

pub(crate) const TABS: [StoryType; 4] = [
    StoryType::Top,
    StoryType::New,
    StoryType::Best,
    StoryType::Saved,
];

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Options {
    start: usize,
    pub compact: bool,
    pub comments_only: bool,
    pub sky: usize,
    pub list_only: bool,
}
#[derive(Default)]
pub(crate) struct Display {
    pub prefs: Options,
    draft: Option<(usize, Options)>,
    pub error: Option<String>,
    pub citations: Vec<(ratatui::layout::Rect, char)>,
    pub comments: ratatui::layout::Rect,
    pub summary: ratatui::layout::Rect,
}
#[derive(Serialize, Deserialize)]
struct Session {
    prefs: Options,
    last: StoryType,
    positions: HashMap<StoryType, FeedPosition>,
}
impl App {
    pub fn restore_display(&mut self) {
        let Some(root) = state_root() else { return };
        self.restore_session(&root);
    }
    fn restore_session(&mut self, root: &Path) {
        let path = root.join("reader.json");
        let result = fs::read(&path).and_then(|b| Ok(serde_json::from_slice::<Session>(&b)?));
        match result {
            Ok(state) => {
                self.display.prefs = state.prefs;
                self.display.prefs.sky %= 3;
                self.display.prefs.start %= 5;
                self.feed_positions = state.positions;
                self.story_type = TABS
                    .get(self.display.prefs.start)
                    .copied()
                    .unwrap_or(state.last);
                self.current_page = self
                    .feed_positions
                    .get(&self.story_type)
                    .map_or(1, |p| p.page.clamp(1, 1000));
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                self.story_type = TABS[0];
            }
            Err(_) => {
                self.display.error = Some("Cannot read reader.json · preferences unchanged".into())
            }
        }
    }
    pub fn save_display(&mut self) {
        if self.snapshot.is_some() || self.display.error.is_some() {
            return;
        }
        self.remember_feed_position();
        let Some(root) = state_root() else { return };
        if self.write_session(&root).is_err() {
            self.display.error = Some("Could not save terminal preferences".into());
        }
    }
    fn write_session(&self, root: &Path) -> io::Result<()> {
        fs::create_dir_all(root)?;
        let temp = root.join(format!(".reader-{}.tmp", std::process::id()));
        let data = serde_json::to_vec(&Session {
            prefs: self.display.prefs,
            last: self.displayed_story_context().0,
            positions: self.feed_positions.clone(),
        })?;
        let mut opts = fs::OpenOptions::new();
        opts.create_new(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts.open(&temp)?;
        use std::io::Write;
        let result = file
            .write_all(&data)
            .and_then(|_| fs::rename(&temp, root.join("reader.json")));
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result
    }
    pub(crate) fn display_key(&mut self, k: KeyCode) -> bool {
        use KeyCode::*;
        let Some((row, d)) = &mut self.display.draft else {
            if k != Char(',') || self.snapshot.is_some() {
                return false;
            }
            self.display.draft = Some((0, self.display.prefs));
            return true;
        };
        match k {
            Up | Char('k') | BackTab => *row = (*row + 4) % 5,
            Down | Char('j') | Tab => *row = (*row + 1) % 5,
            Left | Right | Char(' ') => {
                let step = usize::from(k == Left);
                match *row {
                    0 => d.start = (d.start + 1 + step * 3) % 5,
                    1 => d.comments_only ^= true,
                    2 => d.list_only ^= true,
                    3 => d.compact ^= true,
                    _ => d.sky = (d.sky + 1 + step) % 3,
                }
            }
            Enter => {
                self.display.prefs = *d;
                self.display.draft = None;
                self.save_display();
            }
            Esc | Char('q') => self.display.draft = None,
            _ => {}
        }
        true
    }
    pub(crate) fn display_open(&self) -> bool {
        self.display.draft.is_some()
    }
    pub(crate) fn display_panel(&self, f: &mut Frame) {
        let Some((row, d)) = self.display.draft else {
            return;
        };
        let t = self.theme();
        render_modal(f, t, None, "Reader settings", |_, _| {
            let mut lines = vec![];
            for (i, (name, value)) in [
                (
                    "Launch feed",
                    TABS.get(d.start)
                        .map_or("Last used", StoryType::display_name),
                ),
                (
                    "Open stories",
                    if d.comments_only {
                        "Comments only"
                    } else {
                        "With article"
                    },
                ),
                (
                    "Feed preview",
                    if d.list_only {
                        "Hidden"
                    } else {
                        "When space allows"
                    },
                ),
                ("Spacing", if d.compact { "Compact" } else { "Comfortable" }),
                ("Landscape", ["Motion", "Still", "Off"][d.sky]),
            ]
            .into_iter()
            .enumerate()
            {
                lines.push(Line::from(vec![
                    Span::styled(
                        format!("  {name:<18}"),
                        if i == row { t.accent } else { t.dim },
                    ),
                    Span::styled(
                        if i == row {
                            format!("‹ {value} ›")
                        } else {
                            value.into()
                        },
                        t.fg,
                    ),
                ]))
            }
            lines.push(Line::raw(""));
            lines.push(Line::styled(
                "j/k Move   ←/→ Change   Enter Save   Esc Cancel",
                t.dim,
            ));
            (lines, None)
        })
    }
}

#[test]
fn settings_cancel_is_inert_and_the_last_feed_resumes_without_story_text() {
    let mut app = App::new();
    for k in [KeyCode::Char(','), KeyCode::Right, KeyCode::Esc] {
        assert!(app.display_key(k));
    }
    assert_eq!(app.display.prefs.start, 0);
    app.display.prefs.start = 4;
    app.story_type = StoryType::New;
    app.current_page = 3;
    app.display.prefs.compact = true;
    app.feed_positions.insert(
        StoryType::New,
        FeedPosition {
            page: 3,
            selected_id: Some(7),
            index: 2,
            scroll: 1,
        },
    );
    let root = std::env::temp_dir().join(format!("hn-reader-state-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    app.write_session(&root).unwrap();
    let mut restored = App::new();
    restored.restore_session(&root);
    assert_eq!(restored.story_type, StoryType::New);
    assert_eq!(restored.current_page, 3);
    assert_eq!(
        restored.feed_positions[&StoryType::New].selected_id,
        Some(7)
    );
    assert!(restored.display.prefs.compact);
    let path = root.join("reader.json");
    fs::write(&path, b"malformed").unwrap();
    restored.restore_session(&root);
    assert!(restored.display.error.is_some());
    assert_eq!(fs::read(&path).unwrap(), b"malformed");
    fs::remove_file(path).unwrap();
    fs::remove_dir(root).unwrap();
}
