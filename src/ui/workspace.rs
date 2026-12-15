//! Layout for one frame. The same rectangles route clicks and decide preview work.
#[cfg(unix)]
use super::article::Article;
use super::stories::Grid;
use crate::{
    app::{display::TABS, App, View},
    reader::Reader,
};
use crossterm::event::{
    Event, KeyCode, KeyEventKind, MouseButton, MouseEvent, MouseEventKind as Mouse,
};
use ratatui::{layout::Rect, text::Line, Frame};

#[derive(Default)]
pub(crate) struct Workspace {
    area: Rect,
    grid: Grid,
    #[cfg(unix)]
    article: Option<Article>,
    web: u16,
    pub sky: bool,
}
impl Workspace {
    pub fn new(app: &App) -> Self {
        Self {
            #[cfg(unix)]
            article: Article::supported(app).then(Article::default),
            ..Self::default()
        }
    }
    fn modal(app: &App, r: &Reader) -> bool {
        app.show_help
            || app.show_links
            || app.display_open()
            || r.settings_open()
            || app.preview_notice.is_some()
    }
    pub fn draw(&mut self, f: &mut Frame, app: &mut App, r: &mut Reader, tick: usize) {
        self.area = f.area();
        let t = app.theme();
        let modal = Self::modal(app, r);
        let reading = r.is_open();
        self.web = 0;
        #[cfg(unix)]
        if let Some(a) = &mut self.article {
            if reading && !modal {
                self.web = a.width(self.area);
            }
            a.update(self.web, self.area.height);
        }
        if reading || r.settings_open() {
            f.buffer_mut().set_style(self.area, t.canvas());
            let mut width = self.area.width - self.web;
            // Opening help or a picker must not reflow the underlying thread.
            #[cfg(unix)]
            if reading && modal {
                if let Some(a) = &self.article {
                    let web = a.width(self.area);
                    if web < self.area.width {
                        width -= web;
                    }
                }
            }
            let mut rect = Rect { width, ..self.area };
            #[cfg(unix)]
            if width < self.area.width {
                let a = self.article.as_ref().unwrap();
                if width > 0 {
                    let style = if a.focused() { t.dim } else { t.accent };
                    f.render_widget(
                        Line::styled("  DISCUSSION", style),
                        Rect { height: 1, ..rect },
                    );
                    f.render_widget(
                        Line::styled("━".repeat(width as usize), style),
                        Rect {
                            height: 1,
                            y: 1,
                            ..rect
                        },
                    );
                    rect.y += 2;
                    rect.height -= 2;
                }
                if !modal {
                    a.paint(
                        f,
                        Rect {
                            x: width,
                            width: self.web,
                            ..self.area
                        },
                        t,
                    );
                }
            }
            if width > 0 {
                r.render_area(f, app, tick, rect);
            }
            self.sky = width >= 50 && rect.height >= 40 && r.shows_landscape();
        } else {
            self.grid = Grid::measure(app, self.area);
            self.sky = !self.grid.sky.is_empty();
            f.buffer_mut().set_style(self.area, t.canvas());
            super::stories::render_grid(f, app, tick, self.grid);
        }
        self.sky &= !modal && t.motion && app.display.prefs.sky == 0;
        app.display_panel(f);
    }
    pub fn preview(&self, app: &App, r: &Reader) -> Option<i32> {
        if r.is_open() || r.settings_open() || self.grid.preview.is_empty() {
            return None;
        }
        Some(app.selected_story()?.id)
    }
    pub fn web_visible(&self) -> bool {
        self.web > 0
    }
    pub fn starting(&self) -> bool {
        #[cfg(unix)]
        if let Some(a) = &self.article {
            return a.pending();
        }
        false
    }
    pub fn input(&mut self, e: Event, app: &mut App, r: &mut Reader) -> Option<KeyCode> {
        use KeyCode::*;
        let modal = Self::modal(app, r);
        let mut k = match e {
            Event::Key(event) if event.kind == KeyEventKind::Press => event.code,
            Event::Mouse(m) if !modal => self.mouse(m, app, r)?,
            _ => return None,
        };
        if modal && !app.display_open() {
            #[cfg(unix)]
            if app.show_links && Article::fits(self.area) && matches!(k, Enter | Char('o')) {
                if let Some(a) = &mut self.article {
                    if let Some(url) = app.current_links().get(app.link_cursor) {
                        a.link(url);
                    }
                    app.show_links = false;
                    return None;
                }
            }
            return Some(k);
        }
        if app.display_key(k) {
            return None;
        }
        if matches!(app.view, View::Stories) {
            match k {
                Char('w') if self.area.width >= 106 => {
                    app.display.prefs.list_only ^= true;
                    return None;
                }
                Tab | BackTab => {
                    let pos = TABS.iter().position(|&t| t == app.story_type)?;
                    let next = (pos + if k == Tab { 1 } else { TABS.len() - 1 }) % TABS.len();
                    return Some(Char((b'1' + next as u8) as char));
                }
                Char('h') => return Some(Left),
                Char('l') => return Some(Right),
                Enter if app.display.prefs.comments_only => k = Char('c'),
                _ => {}
            }
            #[cfg(unix)]
            if let Some(a) = &mut self.article {
                if matches!(k, Enter | Char('o' | 'c')) {
                    let s = app.selected_story()?;
                    if k == Char('o') && !Article::fits(self.area) {
                        return Some(Char('O'));
                    }
                    a.open(s.id, &s.url, k);
                    return Some(Char('c'));
                }
            }
        } else {
            #[cfg(unix)]
            if let Some(a) = &mut self.article {
                if a.focused() && self.web == 0 {
                    a.key(Esc, self.area);
                }
                if k == Char('o') && !a.focused() && r.source_id().is_none() {
                    if app.can_continue_thread() {
                        return Some(k);
                    }
                    if !Article::fits(self.area) {
                        return Some(Char('O'));
                    }
                }
                if (a.focused() || r.source_id().is_none()) && a.key(k, self.area) {
                    return None;
                }
            }
        }
        Some(k)
    }
    fn mouse(&mut self, m: MouseEvent, app: &mut App, r: &mut Reader) -> Option<KeyCode> {
        use KeyCode::*;
        let (x, y) = (m.column, m.row);
        let click = matches!(m.kind, Mouse::Down(MouseButton::Left));
        #[cfg(unix)]
        if let Some(a) = &mut self.article {
            if self.web > 0 && x >= self.area.width - self.web {
                if y >= 2 && y < self.area.height - 3 {
                    a.mouse(m, self.area.width - self.web);
                }
                return None;
            }
            if a.focused() && (click || matches!(m.kind, Mouse::ScrollDown | Mouse::ScrollUp)) {
                a.key(Esc, self.area);
            }
        }
        let summary = r.is_open() && app.display.summary.contains((x, y).into());
        match m.kind {
            Mouse::ScrollDown => return Some(if summary { Char('J') } else { Down }),
            Mouse::ScrollUp => return Some(if summary { Char('K') } else { Up }),
            _ if !click => return None,
            _ => {}
        }
        if r.is_open() {
            if summary {
                return app
                    .display
                    .citations
                    .iter()
                    .find(|(a, _)| a.contains((x, y).into()))
                    .map(|(_, c)| Char(*c));
            }
            if r.source_id().is_none() && app.display.comments.contains((x, y).into()) {
                let activate = app.click_comment(y)?;
                r.focus_comments();
                return activate.then_some(Enter);
            }
            return None;
        }
        if y == u16::from(self.area.height >= 7) {
            let mut start = 6;
            for (n, t) in TABS.iter().enumerate() {
                let end = start + 2 + t.display_name().len() as u16;
                if (start..end).contains(&x) {
                    return Some(Char((b'1' + n as u8) as char));
                }
                start = end + 3;
            }
        }
        if self.grid.preview.contains((x, y).into()) {
            return Some(Char('c'));
        }
        let i = self.grid.hit(app, x, y)?;
        if i == app.selected_index {
            return Some(Enter);
        }
        app.jump_selection(i);
        None
    }
}

#[cfg(all(unix, test))]
#[test]
fn undersized_windows_keep_explicit_article_opens_available() {
    use crossterm::event::KeyCode::Char;
    let mut app = App::new();
    app.view_comments(1, "story".into(), "https://example.org".into());
    let mut r = Reader::default();
    let mut ws = Workspace {
        article: Some(Article::default()),
        area: Rect::new(0, 0, 100, 20),
        ..Workspace::default()
    };
    assert_eq!(
        ws.input(Event::Key(Char('o').into()), &mut app, &mut r),
        Some(Char('O'))
    );
}
