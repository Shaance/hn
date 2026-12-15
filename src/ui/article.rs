//! A story owns its browser. Layout and modal changes only affect placement.
use super::{
    balloon,
    embedded::{Browser, MARKS},
};
use crate::{
    app::App,
    theme::Theme,
    url_open::{open_story_url, safe_story_url},
};
use crossterm::event::{KeyCode, MouseEvent, MouseEventKind};
use ratatui::{layout::Rect, style::Modifier, text::Line, Frame};
use std::io;

#[derive(Default, PartialEq, Eq, Clone, Copy)]
enum Mode {
    #[default]
    Reading,
    Comments,
    Web,
    FullWeb,
}

#[derive(Default)]
pub(crate) struct Article {
    owner: Option<i32>,
    mode: Mode,
    page: Option<Browser>,
    target: String,
    failure: Option<String>,
    size: Option<(u16, u16, u16, u16)>,
}
fn browser_installed(path: &std::ffi::OsStr) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::env::split_paths(path).any(|dir| {
        dir.join("terminal-browser")
            .metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    })
}

impl Article {
    pub fn supported(app: &App) -> bool {
        cfg!(target_os = "macos")
            && app.snapshot.is_none()
            && app.theme().sky()
            && std::env::var("TERM_PROGRAM").as_deref() == Ok("ghostty")
            && std::env::var_os("TMUX").is_none()
            && std::env::var_os("STY").is_none()
            && std::env::var_os("PATH")
                .as_deref()
                .is_some_and(browser_installed)
    }
    pub fn open(&mut self, id: i32, url: &str, key: KeyCode) {
        if self.owner != Some(id) {
            *self = Self {
                owner: Some(id),
                target: safe_story_url(url, id),
                ..Self::default()
            };
        }
        self.mode = match key {
            KeyCode::Char('c') => Mode::Comments,
            KeyCode::Char('o') => Mode::Web,
            _ => Mode::Reading,
        };
    }
    pub fn focused(&self) -> bool {
        matches!(self.mode, Mode::Web | Mode::FullWeb)
    }
    pub fn fits(area: Rect) -> bool {
        area.width >= 60 && area.height >= 24
    }
    pub fn width(&self, area: Rect) -> u16 {
        if self.owner.is_none() || self.mode == Mode::Comments || !Self::fits(area) {
            return 0;
        }
        if self.mode == Mode::FullWeb || area.width < 112 {
            if self.focused() {
                area.width
            } else {
                0
            }
        } else {
            area.width / 2
        }
    }
    pub fn pending(&self) -> bool {
        self.page.as_ref().is_some_and(|p| !p.placed)
    }
    fn fail(&mut self, e: io::Error) {
        self.failure = Some(if e.kind() == io::ErrorKind::NotFound {
            "terminal-browser unavailable".into()
        } else {
            e.to_string()
        });
        self.page = None;
    }
    pub fn update(&mut self, width: u16, height: u16) {
        if width > 0 && self.failure.is_none() {
            let Ok(s) = crossterm::terminal::window_size() else {
                self.fail(io::Error::other("Terminal size unavailable"));
                return;
            };
            let cell = |px: u16, n: u16| px.saturating_add(n / 2).checked_div(n).unwrap_or(0);
            let (cw, ch) = (cell(s.width, s.columns), cell(s.height, s.rows));
            if cw == 0 || ch == 0 {
                self.fail(io::Error::other("Missing terminal pixel size"));
                return;
            }
            self.size = Some((
                width.min(MARKS.len() as u16),
                (height - 5).min(MARKS.len() as u16),
                cw,
                ch,
            ));
            if self.page.is_none() {
                match Browser::start(&self.target) {
                    Ok(page) => self.page = Some(page),
                    Err(e) => self.fail(e),
                }
            }
        }
        // A hidden browser still needs to finish the handshake at its last visible size.
        if let (Some(page), Some((w, h, cw, ch))) = (&mut self.page, self.size) {
            if let Err(e) = page.update(w, h, cw, ch) {
                if width > 0 {
                    self.fail(e)
                } else {
                    self.page = None;
                }
            }
        }
    }
    pub fn paint(&self, f: &mut Frame, area: Rect, t: Theme) {
        let left = area.x;
        let label = if self.focused() { t.accent } else { t.dim };
        f.render_widget(
            Line::styled("  ARTICLE", label.add_modifier(Modifier::BOLD)),
            Rect { height: 1, ..area },
        );
        f.render_widget(
            Line::styled("━".repeat(area.width as usize), label),
            Rect {
                y: 1,
                height: 1,
                ..area
            },
        );
        if let Some(page) = &self.page {
            if page.placed {
                page.paint(f.buffer_mut(), left as usize)
            } else {
                let url = reqwest::Url::parse(&self.target).ok();
                let host = url.as_ref().and_then(|u| u.host_str()).unwrap_or("article");
                balloon::paint(
                    f.buffer_mut(),
                    left as usize,
                    host,
                    page.started.elapsed(),
                    !t.motion,
                );
            }
        } else if let Some(msg) = &self.failure {
            f.render_widget(
                Line::styled(format!("  {msg}"), t.error),
                Rect {
                    y: 5,
                    height: 1,
                    ..area
                },
            );
        }
        let hint = if self.failure.is_some() {
            if self.focused() {
                "  r Retry   O Open externally   Esc Comments"
            } else {
                "  o Focus to retry   O Open externally"
            }
        } else if self.focused() && f.area().width < 112 {
            "  j/k Scroll   [ ] History   Esc Comments   O External"
        } else if self.focused() {
            "  j/k Scroll   [ ] History   Esc Comments   w Zoom"
        } else {
            "  w Zoom   O Open externally"
        };
        f.render_widget(
            Line::styled(hint, label),
            Rect {
                y: area.bottom() - 1,
                height: 1,
                ..area
            },
        );
    }
    pub fn mouse(&mut self, m: MouseEvent, left: u16) {
        use MouseEventKind::*;
        let (kind, button) = match m.kind {
            Down(crossterm::event::MouseButton::Left) => {
                if !self.focused() {
                    self.mode = Mode::Web;
                }
                ("down", "left")
            }
            Up(crossterm::event::MouseButton::Left) => ("up", "left"),
            ScrollDown => ("scrolldown", "none"),
            ScrollUp => ("scrollup", "none"),
            _ => return,
        };
        if let Some(p) = &mut self.page {
            if let Err(e) = p.mouse(m.column - left, m.row - 2, kind, button, 1) {
                self.fail(e);
            }
        }
    }
    pub fn link(&mut self, url: &str) {
        let Ok(url) = reqwest::Url::parse(url) else {
            return;
        };
        if !matches!(url.scheme(), "https" | "http") {
            return;
        }
        self.target = url.to_string();
        self.failure = None;
        self.mode = Mode::Web;
        if let Some(page) = self.page.as_mut().filter(|p| p.placed) {
            page.navigate(url);
        } else {
            self.page = None;
        }
    }
    pub fn key(&mut self, k: KeyCode, area: Rect) -> bool {
        use KeyCode::*;
        use Mode::*;
        match k {
            Char('o') => self.mode = Web,
            Char('w') if area.width >= 112 && Self::fits(area) => {
                self.mode = match self.mode {
                    Reading => Comments,
                    Comments => Reading,
                    Web => FullWeb,
                    FullWeb => Web,
                }
            }
            _ if !self.focused() => return false,
            Esc | Left | Char('q') => self.mode = Reading,
            Char('r') if self.failure.is_some() => self.failure = None,
            Char('O') => {
                let id = self.owner.unwrap_or(0);
                if let Some(page) = &mut self.page {
                    page.open_external(self.target.clone(), id);
                } else if open_story_url(&self.target, id).is_err() {
                    self.fail(io::Error::other("Cannot open externally"));
                }
            }
            Char('?' | 's' | 'M' | ',') => return false,
            _ => {
                let width = self.width(area);
                let Some(page) = self.page.as_mut() else {
                    return true;
                };
                let result = match k {
                    Char('[' | ']') => page.history(k == Char(']')),
                    Char('j' | 'k' | ' ') | Down | Up | PageDown | PageUp => {
                        let up = matches!(k, Char('k') | Up | PageUp);
                        let n = if matches!(k, PageDown | PageUp | Char(' ')) {
                            7
                        } else {
                            1
                        };
                        page.mouse(
                            width / 2,
                            area.height / 2,
                            if up { "scrollup" } else { "scrolldown" },
                            "none",
                            n,
                        )
                    }
                    _ => return true,
                };
                if let Err(e) = result {
                    self.fail(e);
                }
            }
        }
        true
    }
}

#[test]
fn focus_and_resize_preserve_the_page_until_the_story_changes() {
    use KeyCode::*;
    let mut a = Article::default();
    let wide = Rect::new(0, 0, 168, 52);
    let compact = Rect::new(0, 0, 80, 24);
    a.open(1, "https://example.org", Enter);
    assert_eq!(a.width(wide), 84);
    assert_eq!(a.width(compact), 0);
    assert!(a.key(Char('o'), compact));
    assert_eq!(a.width(compact), 80);
    assert!(a.key(Char('w'), wide));
    assert_eq!(a.width(wide), 168);
    a.link("https://example.org/new");
    assert!(a.key(Esc, wide));
    assert!(!a.key(Esc, wide));
    a.open(1, "https://example.org", Enter);
    assert_eq!(a.target, "https://example.org/new");
    a.fail(io::Error::other("disconnected"));
    assert!(!a.key(Char('r'), wide));
    a.key(Char('o'), wide);
    assert!(a.key(Char('r'), wide));
    assert!(a.failure.is_none());
    a.open(2, "https://example.org/two", Char('c'));
    assert_eq!(a.width(wide), 0);
    assert_eq!(a.target, "https://example.org/two");
}

#[test]
fn embedding_requires_an_executable_launcher() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("hn-path-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("terminal-browser");
    assert!(!browser_installed(dir.as_os_str()));
    std::fs::write(&path, b"").unwrap();
    assert!(!browser_installed(dir.as_os_str()));
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert!(browser_installed(dir.as_os_str()));
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
}
