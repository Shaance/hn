//! One cancellable, read-only preview. No reading session or inference is started.
use crate::{
    app::{App, Comment},
    tui::AppMessage,
    HackerNewsCliService, HackerNewsCliServiceImpl,
};
use ratatui::{
    layout::Rect,
    style::Modifier,
    text::{Line, Span},
    widgets::Paragraph,
    Frame,
};
use tokio::{sync::mpsc::UnboundedSender, task::AbortHandle};

#[derive(Default)]
pub(crate) struct Preview {
    id: Option<i32>,
    generation: u64,
    pending: Option<AbortHandle>,
    rows: Vec<Comment>,
    failed: bool,
    retry: bool,
}
impl Preview {
    pub(crate) fn refresh(&mut self) {
        self.generation += 1;
        self.retry = true;
    }
    fn reset(&mut self) {
        if let Some(task) = self.pending.take() {
            task.abort();
        }
        self.generation += 1;
        self.id = None;
        self.rows.clear();
        self.failed = false;
    }
    pub(crate) fn follow(
        &mut self,
        id: Option<i32>,
        service: &HackerNewsCliServiceImpl,
        tx: &UnboundedSender<AppMessage>,
    ) {
        if id != self.id {
            self.reset();
        } else if !self.retry {
            return;
        } else if let Some(task) = self.pending.take() {
            task.abort();
        }
        self.retry = false;
        self.id = id;
        let Some(id) = id else { return };
        let generation = self.generation;
        let api = service.clone();
        let tx = tx.clone();
        self.pending = Some(
            tokio::spawn(async move {
                let result = async {
                    let ids = api.top_level_comment_ids(id).await?;
                    let ids = &ids[..ids.len().min(5)];
                    let rows = api.fetch_comment_children(ids, 0).await?;
                    Ok((rows, ids.len()))
                }
                .await;
                let _ = tx.send(AppMessage::Preview {
                    id,
                    generation,
                    result,
                });
            })
            .abort_handle(),
        );
    }
    pub(crate) fn finish(
        &mut self,
        id: i32,
        generation: u64,
        result: anyhow::Result<(Vec<Comment>, usize)>,
    ) {
        if self.id != Some(id) || generation != self.generation {
            return;
        }
        self.pending = None;
        if let Ok((mut rows, n)) = result {
            self.failed = rows.len() != n;
            if !self.failed || self.rows.is_empty() {
                for c in &mut rows {
                    c.text = c.text.split_whitespace().collect::<Vec<_>>().join(" ");
                }
                self.rows = rows;
            }
        } else {
            self.failed = true;
        }
    }
}

pub(crate) fn paint(f: &mut Frame, area: Rect, app: &App) {
    let Some(story) = app.selected_story() else {
        return;
    };
    if area.width < 40 || area.height < 6 {
        return;
    }
    let t = app.theme();
    let p = &app.preview;
    let w = usize::from(area.width) - 6;
    let mut body = vec![
        Line::from(vec![
            Span::styled(
                "  DISCUSSION PREVIEW",
                t.lilac().add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!(
                    "{:>width$} comments",
                    story.comments.unwrap_or(0),
                    width = w - 25
                ),
                t.dim,
            ),
        ]),
        Line::styled("━".repeat(w + 6), t.line),
        Line::raw(""),
    ];
    if p.id != Some(story.id) || p.pending.is_some() && p.rows.is_empty() {
        body.push(Line::styled("   Loading discussion…", t.dim));
    } else {
        if p.pending.is_some() {
            body.push(Line::styled("   Refreshing…", t.dim));
        } else if p.failed {
            body.push(Line::styled("   Preview incomplete · r Retry", t.error));
        } else if p.rows.is_empty() {
            body.push(Line::styled("   No comments yet · r Check again", t.dim));
        }
        for c in &p.rows {
            if body.len() >= area.height as usize {
                break;
            }
            let name = if c.deleted { "[deleted]" } else { &c.author };
            let replies = match c.child_ids.len() {
                0 => String::new(),
                1 => "1 reply".into(),
                n => format!("{n} replies"),
            };
            let mut header = Line::from(vec![
                Span::styled(format!("   {name}  "), t.link.add_modifier(Modifier::BOLD)),
                Span::styled(&c.time_ago, t.dim),
            ]);
            header.push_span(Span::styled(
                format!(
                    "{replies:>width$}",
                    width = (w + 3).saturating_sub(header.width())
                ),
                t.dim,
            ));
            body.push(header);
            let mut rows = textwrap::wrap(&c.text, w - 1).into_iter().peekable();
            for i in 0..5 {
                let Some(row) = rows.next() else { break };
                let tail = if i == 4 && rows.peek().is_some() {
                    "…"
                } else {
                    ""
                };
                body.push(Line::styled(format!("   {row}{tail}"), t.fg));
            }
            body.push(Line::raw(""));
        }
    }
    f.render_widget(Paragraph::new(body), area);
}

#[test]
fn a_late_result_cannot_overwrite_a_newer_preview_of_the_same_story() {
    let mut p = Preview {
        id: Some(7),
        ..Preview::default()
    };
    p.refresh();
    p.finish(7, 1, Ok((vec![], 0)));
    p.finish(7, 0, Err(anyhow::anyhow!("stale request")));
    p.finish(9, 1, Err(anyhow::anyhow!("other story")));
    assert!(!p.failed);
    p.finish(7, 1, Ok((vec![], 1)));
    assert!(p.failed);
}
