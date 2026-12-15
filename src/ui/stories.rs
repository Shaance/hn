//! Stories list view rendering

use crate::app::{display::TABS, App, StoryType, SELECTION_GLIDE};
use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, Paragraph},
    Frame,
};
use tachyonfx::{fx, ColorSpace, Interpolation};

use super::widgets;
use std::{
    ops::Range,
    time::{Duration, Instant},
};

const FEED_TAB_EASE: Duration = Duration::from_millis(160);

#[derive(Clone, Copy, Default)]
pub(crate) struct Grid {
    pub list: Rect,
    pub preview: Rect,
    pub sky: Rect,
    pub stride: usize,
    pub columns: usize,
}
impl Grid {
    pub fn measure(app: &App, area: Rect) -> Self {
        let prefs = app.display.prefs;
        let w = area.width;
        let h = area.height;
        let visible = !prefs.list_only && w >= 106 && h >= 18 && !app.stories.is_empty();
        let width = if !visible {
            w
        } else if w >= 160 {
            (w as u32 * 63 / 100) as u16
        } else {
            w / 2
        };
        let top = u16::from(h >= 7);
        let sky_band = if app.theme().sky() && prefs.sky != 2 && w >= 50 && h >= 34 {
            (h - 31).min(8)
        } else {
            0
        };
        Self {
            list: Rect::new(
                0,
                top + 2 + sky_band,
                width,
                h.saturating_sub(top + 4 + sky_band),
            ),
            preview: Rect::new(width, top, w - width, h.saturating_sub(top + 2)),
            // Reserve the last row of the landscape for space above the first story.
            sky: Rect::new(0, top + 2, width, sky_band.saturating_sub(1)),
            stride: if prefs.compact || h < 20 {
                2
            } else if h >= 38 {
                4
            } else {
                3
            },
            columns: feed_columns(w, prefs.list_only),
        }
    }
    pub fn cells(&self) -> [Rect; 2] {
        if self.columns == 1 {
            return [self.list, Rect::default()];
        }
        let [left, _, right] = Layout::horizontal([
            Constraint::Fill(1),
            Constraint::Length(1),
            Constraint::Fill(1),
        ])
        .areas(self.list);
        [left, right]
    }
    fn visible_rows(&self) -> usize {
        // The last visible story can omit its blank spacer.
        (usize::from(self.list.height) + usize::from(self.stride > 2)) / self.stride
    }

    pub fn hit(&self, app: &App, x: u16, y: u16) -> Option<usize> {
        let column = self
            .cells()
            .iter()
            .position(|rect| rect.contains((x, y).into()))?;
        let dy = usize::from(y - self.list.y);
        let split = app.stories.len().div_ceil(self.columns);
        let row = app.story_scroll + dy / self.stride;
        let index = row + column * split;
        (dy / self.stride < self.visible_rows()
            && dy % self.stride < if self.stride == 4 { 3 } else { 2 }
            && row < split
            && index < app.stories.len())
        .then_some(index)
    }
}
pub(crate) fn feed_columns(width: u16, list_only: bool) -> usize {
    if width >= 160 || (list_only && width >= 106) {
        2
    } else {
        1
    }
}

/// Render the stories view
pub fn render(f: &mut Frame, app: &mut App, tick: usize) {
    render_grid(f, app, tick, Grid::measure(app, f.area()));
}
pub(super) fn render_grid(f: &mut Frame, app: &mut App, tick: usize, grid: Grid) {
    // Leave room for both chrome bars and at least one complete story.
    let padding = u16::from(f.area().height >= 7);
    let area = Rect {
        y: f.area().y + padding,
        height: f.area().height - padding,
        ..f.area()
    };
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2), // Title and divider
            Constraint::Min(0),    // Stories list
            Constraint::Length(2), // Status bar
        ])
        .split(area);

    // The painted rows and input always describe the destination.

    render_title(
        f,
        Rect {
            width: grid.list.width,
            ..chunks[0]
        },
        app,
        tick,
    );
    if !grid.sky.is_empty() {
        super::landscape::alpine(f.buffer_mut(), grid.sky, tick, app);
    }

    if !app.stories.is_empty() {
        render_stories_list(f, grid, app);
    } else {
        let theme = app.theme();
        let mut lines = if app.is_loading() {
            vec![Line::styled(
                format!("{} Loading stories…", widgets::spinner_frame(tick)),
                theme.dim,
            )]
        } else if let Some(error) = app.error() {
            let mut rows = vec![Line::styled(
                format!("Couldn't load {} stories", app.story_type.display_name()),
                theme.fg,
            )];
            rows.extend(
                textwrap::wrap(error, usize::from(chunks[1].width).max(1))
                    .into_iter()
                    .map(|row| Line::styled(row.into_owned(), theme.dim)),
            );
            rows.push(Line::from(vec![
                Span::styled("r", theme.accent),
                Span::styled(" retry", theme.dim),
            ]));
            rows
        } else if app.story_type == StoryType::Saved {
            vec![
                Line::styled("No saved stories yet", theme.fg),
                Line::styled("Press s on any story to save it", theme.dim),
            ]
        } else {
            vec![
                Line::styled("No stories found", theme.fg),
                Line::from(vec![
                    Span::styled("r", theme.accent),
                    Span::styled(" refresh", theme.dim),
                ]),
            ]
        };
        let height = (lines.len() as u16).min(chunks[1].height);
        lines.truncate(usize::from(height));
        let area = Rect::new(
            chunks[1].x,
            chunks[1].y + (chunks[1].height - height) / 2,
            chunks[1].width,
            height,
        );
        f.render_widget(Paragraph::new(lines).alignment(Alignment::Center), area);
    }

    if let Some((start, _)) = app.feed_switched {
        let elapsed = start.elapsed();
        if elapsed >= FEED_TAB_EASE || !app.theme().motion {
            app.feed_switched = None;
        } else {
            fx::fade_from_fg(app.theme().scrim.fg.unwrap(), (160, Interpolation::QuadOut))
                .with_color_space(ColorSpace::Rgb)
                .process(elapsed.into(), f.buffer_mut(), grid.list);
        }
    }

    super::preview::paint(f, grid.preview, app);
    let status = widgets::render_stories_status(chunks[2], app, tick);
    f.render_widget(status, chunks[2]);

    // Render help overlay if shown
    if app.show_help {
        widgets::render_feed_help(
            f,
            app.theme(),
            app.overlay_opened,
            widgets::feed_arrow_hint(area.width, app),
            app.snapshot.is_some(),
        );
    }
}

/// Render title bar with current story type and page
fn render_title(f: &mut Frame, area: Rect, app: &App, tick: usize) {
    let (display_type, display_page) = app.displayed_story_context();
    let theme = app.theme();
    let mut tabs = vec![
        Span::raw(" "),
        if area.width >= 50 && f.area().height >= 39 && theme.sky() && app.display.prefs.sky != 2 {
            Span::raw("   ")
        } else {
            Span::styled("HN ", theme.brand)
        },
        Span::raw("  "),
    ];
    // Feed switch: the newly active tab eases dim → accent while the previous
    // one eases accent → dim, so tab and list tell one story.
    let tab_ease = app
        .feed_switched
        .filter(|_| app.theme().motion)
        .map(|(start, prev)| {
            let elapsed = Instant::now().saturating_duration_since(start);
            (
                elapsed,
                prev,
                Interpolation::QuadOut
                    .alpha((elapsed.as_secs_f32() / FEED_TAB_EASE.as_secs_f32()).min(1.0)),
            )
        })
        .filter(|(elapsed, _, _)| *elapsed < FEED_TAB_EASE);
    for (idx, story_type) in TABS.iter().enumerate() {
        if idx > 0 {
            tabs.push(Span::raw("   "));
        }
        let active = *story_type == display_type;
        let mut number_style = if active { theme.accent } else { theme.dim };
        if let Some((_, prev, alpha)) = tab_ease {
            if active {
                number_style = Style::default().fg(lerp_color(
                    theme.dim.fg.unwrap(),
                    theme.accent.fg.unwrap(),
                    alpha,
                ));
            } else if *story_type == prev {
                number_style = Style::default().fg(lerp_color(
                    theme.accent.fg.unwrap(),
                    theme.dim.fg.unwrap(),
                    alpha,
                ));
            }
        }
        let name_style = if active {
            number_style.add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
        } else {
            number_style
        };
        tabs.push(Span::styled(format!("{} ", idx + 1), number_style));
        tabs.push(Span::styled(story_type.display_name(), name_style));
    }
    let stale = app.showing_stale_stories();
    let mut status = Vec::new();
    if app.should_show_loading() {
        status.push(Span::styled(
            format!(
                "{} {}  ",
                widgets::spinner_frame(tick),
                if stale { "updating" } else { "loading" }
            ),
            theme.dim,
        ));
    }
    if stale {
        let failed = app.error().is_some() && !app.is_loading();
        status.push(Span::styled(
            format!(
                "{} {} p{}  ",
                if failed { "failed" } else { "fetching" },
                app.story_type.display_name(),
                app.current_page
            ),
            if failed { theme.error } else { theme.dim },
        ));
    }
    if app.snapshot.is_none() {
        status.push(Span::styled(format!("Page {display_page}"), theme.dim));
    }
    let status = Line::from(status);
    let right_width = (status.width() as u16).min(area.width.saturating_sub(2));
    let right_x = area.right().saturating_sub(2 + right_width);
    f.render_widget(
        Block::default()
            .borders(Borders::BOTTOM)
            .border_style(theme.line),
        area,
    );
    if area.height > 1 {
        f.render_widget(
            Line::from(tabs),
            Rect::new(area.x, area.y, right_x.saturating_sub(area.x), 1),
        );
        f.render_widget(
            status.right_aligned(),
            Rect::new(right_x, area.y, right_width, 1),
        );
    }
}

/// Render the list of stories
fn render_stories_list(f: &mut Frame, grid: Grid, app: &mut App) {
    let area = grid.list;
    if area.is_empty() {
        return;
    }

    let count = app.stories.len();
    let columns = grid.columns;
    let split = count.div_ceil(columns);
    let now = Instant::now();
    let glide = app
        .selection_glide
        .filter(|&(start, from, to)| {
            app.theme().motion
                && to == app.selected_index
                && now.saturating_duration_since(start) < SELECTION_GLIDE
                && ((from < split as f32) == (to < split))
        })
        .map(|_| app.selection_glide_position(now));
    if glide.is_none() {
        app.selection_glide = None;
    }

    let visible_rows = grid.visible_rows();
    let selected_row = app.selected_index % split;
    let offset = app
        .story_scroll
        .clamp(
            selected_row.saturating_sub(visible_rows.saturating_sub(1)),
            selected_row,
        )
        .min(split.saturating_sub(visible_rows));
    app.story_scroll = offset;

    let [left, right] = grid.cells();
    if grid.columns == 2 {
        let rule = Rect::new(left.right(), area.y, 1, area.height);
        f.render_widget(
            Block::default()
                .borders(Borders::LEFT)
                .border_style(app.theme().line),
            rule,
        );
    }
    for (column_area, range) in [(left, 0..split), (right, split..count)] {
        let first = (range.start + offset).min(range.end);
        let end = (first + visible_rows).min(range.end);
        if first < end {
            render_story_column(f, column_area, app, first..end, grid.stride, glide);
        }
    }
}

fn shorten(text: &str, width: usize) -> String {
    if Span::raw(text).width() <= width {
        return text.to_owned();
    }
    if width == 0 {
        return String::new();
    }
    let mut s = String::new();
    for ch in text.chars() {
        s.push(ch);
        if Span::raw(&s).width() >= width {
            s.pop();
            break;
        }
    }
    s.push('…');
    s
}
/// Render the visible slice of a column, keeping metadata on a complete row.
fn render_story_column(
    f: &mut Frame,
    area: Rect,
    app: &App,
    indices: Range<usize>,
    stride: usize,
    glide: Option<f32>,
) {
    let (display_type, display_page) = app.displayed_story_context();
    let list_style = if app.is_loading() {
        app.theme().dim.add_modifier(Modifier::DIM)
    } else {
        Style::default()
    };
    let gutter = if area.right() < f.area().right() {
        2
    } else {
        0
    };
    let gliding = glide.is_some();
    let mut flash_cell = None;
    let mut selected_height = 2;
    let items: Vec<ListItem> = indices
        .clone()
        .map(|idx| {
            let story = &app.stories[idx];
            let is_selected = idx == app.selected_index;
            let global_idx = ((display_page - 1) as usize * app.page_size as usize) + idx + 1;

            let theme = app.theme();
            // While gliding, the bar is drawn at the eased row after the list render.
            let indicator = Span::styled(
                if is_selected && !gliding {
                    "▎ "
                } else {
                    "  "
                },
                theme.accent,
            );
            let bookmark = if display_type != StoryType::Saved && app.is_bookmarked(story.id) {
                " ★"
            } else {
                ""
            };
            let rank = format!("{global_idx:>3}  ");
            let space = usize::from(area.width).saturating_sub(2 + rank.len() + gutter);
            let title_width = space.saturating_sub(Span::raw(bookmark).width());
            let mut title = story.title.as_str();
            let mut second = None;
            if stride == 4 && Span::raw(title).width() > title_width {
                let rows = textwrap::wrap(title, title_width.max(1));
                if let Some(first) = rows.first() {
                    let split = first.len().min(title.len());
                    if title.is_char_boundary(split) {
                        second = Some(shorten(title[split..].trim_start(), title_width));
                        title = &title[..split];
                    }
                }
            }
            let title = shorten(title, title_width);
            if !bookmark.is_empty() && app.save_flash.is_some_and(|(id, _)| id == story.id) {
                let x = area.x + 2 + rank.len() as u16 + Span::raw(&title).width() as u16 + 1;
                flash_cell = Some((idx, x, story.id));
            }
            let mut lines = vec![Line::from(vec![
                indicator.clone(),
                Span::styled(rank, theme.dim),
                Span::styled(
                    title,
                    if is_selected {
                        theme.fg.add_modifier(Modifier::BOLD)
                    } else {
                        theme.fg
                    },
                ),
                Span::styled(bookmark, theme.accent),
            ])];

            if let Some(next) = second {
                lines.push(Line::from(vec![
                    indicator.clone(),
                    Span::raw("     "),
                    Span::styled(
                        next,
                        if is_selected {
                            theme.fg.add_modifier(Modifier::BOLD)
                        } else {
                            theme.fg
                        },
                    ),
                ]));
                if is_selected {
                    selected_height = 3;
                }
            }
            let comment_str = match story.comments {
                Some(1) => "1 comment".to_string(),
                Some(n) => format!("{n} comments"),
                None => "discuss".to_string(),
            };

            let host = reqwest::Url::parse(&story.url)
                .ok()
                .and_then(|url| url.host_str().map(str::to_owned))
                .filter(|host| host != "news.ycombinator.com")
                .unwrap_or_else(|| "HN discussion".into());
            let details = format!("{host} · {} · {} points · ", story.author, story.score);
            if details.chars().count() + comment_str.len() + story.time_ago.len() + 3 <= space {
                lines.push(Line::from(vec![
                    indicator,
                    Span::raw("     "),
                    Span::styled(details, theme.dim),
                    Span::styled(comment_str, theme.fg),
                    Span::styled(format!(" · {}", story.time_ago), theme.dim),
                ]));
            } else {
                let stats = format!(
                    "  {} · {} pts · {}",
                    story.time_ago, story.score, comment_str
                );
                let stats = if stats.len() + host.len() > space {
                    format!(
                        "  {} · {} pts · {} ↳",
                        story.time_ago,
                        story.score,
                        story.comments.unwrap_or_default()
                    )
                } else {
                    stats
                };
                let room = space.saturating_sub(Span::raw(&stats).width());
                let host = shorten(host.trim_start_matches("www."), room);
                lines.push(Line::from(vec![
                    indicator,
                    Span::raw("     "),
                    Span::styled(format!("{host:room$}"), theme.lilac()),
                    Span::styled(stats, theme.dim),
                ]));
            }
            if idx + 1 < indices.end {
                lines.resize(stride, Line::raw(""));
            }
            ListItem::new(lines)
        })
        .collect();

    let list = List::new(items).style(list_style);

    f.render_widget(list, area);
    // Apply after text rendering, which resets continuation cells of wide characters.
    let first = indices.start;
    if indices.contains(&app.selected_index) {
        let position = glide.unwrap_or(app.selected_index as f32);
        let row = ((position - first as f32) * stride as f32).round().max(0.0) as u16;
        let y = area.y.saturating_add(row);
        let selected = Rect::new(area.x, y, area.width, selected_height).intersection(area);
        f.buffer_mut().set_style(selected, app.theme().sel);
        if gliding && !selected.is_empty() {
            f.buffer_mut()
                .set_string(area.x, y, "▎", app.theme().accent);
        }
    }
    if let Some((index, x, id)) = flash_cell.filter(|(index, _, _)| *index >= first) {
        let y = area.y + ((index - first) * stride) as u16;
        let cell = Rect::new(x, y, 1, 1).intersection(area);
        app.render_save_flash(f.buffer_mut(), cell, id);
    }
}

/// Interpolate two colors; non-RGB colors fall back to the target.
fn lerp_color(from: Color, to: Color, t: f32) -> Color {
    match (from, to) {
        (Color::Rgb(r1, g1, b1), Color::Rgb(r2, g2, b2)) => {
            let lerp = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t) as u8;
            Color::Rgb(lerp(r1, r2), lerp(g1, g2), lerp(b1, b2))
        }
        _ => to,
    }
}
