//! Story opening, reading navigation and capture actions.

use super::{App, Arrival, Notice, Live};
use std::sync::Arc;
use hn_lib::HNCLIItem;
use rune::Tx;
use crate::bridge::SectionWork;
use crate::story_io::{StoryRequest, StoryUpdate};
use crate::story::{ArticleState, ArticleSummaryState, Story, SummaryRequest, SummaryState};
use super::input::reveal_citation;

impl App {
    /// Open `story`: the split springs open and its independent captures start.
    pub(super) fn open_story(&mut self, story: HNCLIItem) {
        self.hide_live();
        if !matches!(&self.live,
            Live::Created { story_id, .. } | Live::Failed { story_id, .. } if *story_id == story.id)
        {
            self.live = Live::Idle;
        }
        // A newly mounted story-keyed region must report current bounds before showing.
        if self.story.as_ref().is_none_or(|open| open.id() != story.id) {
            self.live_bounds = None;
        }
        // Returning to the feed has its own arrival, independent of this page's fill.
        self.feed_revision = 0;
        self.pending_arrival = None;
        self.arrival = None;
        self.park_story();
        self.inspector.get_mut().set_open(true);
        if let Some(mut reading) = self.readings.remove(&story.id) {
            self.bridge.resume_story(story.id);
            reading.story = story;
            let unrequested = reading.summary_request.is_none();
            self.story = Some(reading);
            if unrequested {
                self.start_automatic_summary();
            }
        } else {
            let mut open = Story::opening(story.clone(), self.configured() && self.config.automatic);
            self.restore_summary(&mut open);
            self.story = Some(open);
            self.request_story(story);
        }
    }

    fn restore_summary(&self, open: &mut Story) {
        let Some(store) = &self.summary_store else { return; };
        let article = store.load_article(open.id()).map(|saved| (saved.data, store.age(saved.header.saved_at)));
        let discussion = store.load_discussion(open.id()).map(|saved| (saved.data, store.age(saved.header.saved_at)));
        open.restore_summary(article, discussion);
    }

    /// The row the feed has selected, if it is a story that loaded.
    pub(super) fn open_selected(&mut self) {
        let Some(id) = self.feed.selected_id() else {
            return;
        };
        self.open_id(id);
    }

    /// Open the current story's real page in the system browser with
    /// [`hn_lib::url_open::open_story_url`] — the same safe path the TUI uses
    /// (http/https only, falls back to the HN item page). No-op in headless runs.
    pub(super) fn open_current_external(&mut self) {
        if self.headless {
            return;
        }
        let item = self
            .story
            .as_ref()
            .map(|open| open.story.clone())
            .or_else(|| {
                let id = self.feed.selected_id()?;
                self.feed.stories.iter().find(|s| s.id == id).cloned()
            });
        if let Some(story) = item {
            if let Err(err) = hn_lib::url_open::open_story_url(&story.url, story.id) {
                self.feed.error = Some(err.to_string());
            }
        }
    }

    /// Open `id`, wherever the press came from: the row itself, or `Enter` on the
    /// selected row.
    pub(super) fn open_id(&mut self, id: i32) {
        let Some(story) = self
            .feed
            .stories
            .iter()
            .find(|story| story.id == id)
            .cloned()
        else {
            return;
        };
        if self.feed.failed.contains(&story.id) {
            return;
        }
        self.open_story(story);
    }

    /// Start the article and discussion captures; summary follows the discussion.
    fn request_story(&mut self, story: HNCLIItem) {
        let request = StoryRequest {
            story,
            config: self.config.clone(),
        };
        self.bridge.request_story(self.source.clone(), request);
        if self.headless {
            self.finish_story_now();
        }
    }

    pub(super) fn take_story_update(&mut self) -> Option<StoryUpdate> {
        let configured = self.configured();
        let article = self.story.as_ref().is_some_and(|story|
            matches!(story.article_summary, ArticleSummaryState::Generating { .. }));
        let discussion = self.story.as_ref().is_some_and(|story| story.summary.is_generating());
        let manual = self.story.as_ref().is_some_and(|s| matches!(s.summary_request, Some(SummaryRequest::OnDemand | SummaryRequest::Regenerate)));
        self.bridge.take_story(&self.config, manual, configured && article, configured && discussion)
    }

    pub(super) fn land_story_update(&mut self, update: StoryUpdate) -> bool {
        self.story.as_mut().is_some_and(|story| story.land_update(update, self.summary_store.as_mut()))
    }

    fn finish_story_now(&mut self) {
        while self.bridge.is_story_pending() {
            if let Some(update) = self.take_story_update() {
                self.land_story_update(update);
            } else {
                std::thread::yield_now();
            }
        }
    }

    /// `Esc` from the split: back to the feed, with the feed's request untouched.
    pub(crate) fn close_story(&mut self) {
        self.hide_live();
        self.park_story();
        self.inspector.get_mut().set_open(false);
        self.arrival = (!self.reduced).then_some(Arrival::Back);
    }

    fn park_story(&mut self) {
        if let Some(mut story) = self.story.take() {
            story.close_links();
            story.close_source();
            story.pending_reply = None;
            story.refreshing_comments = false;
            self.bridge.park_story(story.id());
            self.readings.insert(story.id(), story);
        }
    }

    /// Unwind the same reading layers for Escape, the footer and the mouse Back button.
    pub(crate) fn story_back(&mut self, tx: &mut Tx) -> bool {
        if self.settings.is_some() || self.help { return false; }
        let Some(story) = self.story.as_mut() else { return false; };
        if story.close_links() { return true; }
        if story.close_source() {
            reveal_citation(story, tx, true);
        } else {
            self.close_story();
            // The feed's scroll viewport is remounted on return.
            tx.scroll_to_instant("feed-list", 0.0, self.feed_scroll_y.get());
        }
        true
    }

    /// The open story, for the views' press handlers: a press on a comment row, a trail segment
    /// or a link is a transition on the thread, and the thread lives here.
    pub(crate) fn story_mut(&mut self) -> Option<&mut Story> {
        self.story.as_mut()
    }

    pub(crate) fn story(&self) -> Option<&Story> { self.story.as_ref() }

    pub(crate) fn load_replies(&mut self, parent: i32, retry: bool) {
        if let Some(story) = self.story.as_mut() {
            if story.source().is_none() { story.clear_citation_focus(); }
            story.with_thread(|thread| { thread.select(parent); });
        }
        let Some(story) = self.story.as_mut() else { return; };
        let Some(request) = story.request_replies(parent, retry) else { return; };
        let depth = story.thread.tree_depth(parent).expect("reply parent exists") as usize + 1;
        if self.headless {
            let filled = self.bridge.replies_now(&self.source, request, depth);
            if let Some(story) = self.story.as_mut() { story.land_replies(filled); }
        } else {
            self.bridge.request_replies(Arc::clone(&self.source), request, depth);
        }
    }

    /// Opening a citation also starts the first reply batch without moving the discussion cursor.
    pub(crate) fn open_citation(&mut self, index: usize) {
        if self.story.as_mut().is_some_and(|story| story.select_citation(index)) {
            self.load_source_replies();
        }
    }

    pub(super) fn load_source_replies(&mut self) {
        let id = self.story.as_ref().and_then(|story| {
            let id = story.source()?.id();
            (story.thread.children_of(id).is_empty() && story.thread.reply_batch(id, false).is_some()).then_some(id)
        });
        if let Some(id) = id { self.load_replies(id, false); }
    }

    pub(crate) fn choose_links(&mut self) {
        if !self.story.as_mut().is_some_and(|story| story.open_links()) {
            self.toast = Some(Notice { message: "No links in this post or selected comment".to_string(), until: f64::INFINITY, show_dot: true });
        }
    }

    pub(crate) fn activate_comment(&mut self, id: i32) {
        let Some(story) = self.story.as_mut() else { return; };
        if story.source().is_none() { story.clear_citation_focus(); }
        story.with_thread(|thread| { thread.select(id); });
        if story.pending_reply.as_ref().is_some_and(|request| request.batch.parent_id() == id) {
            story.with_thread(|thread| { if thread.is_folded(id) { thread.unfold(); } else { thread.fold(); } });
            return;
        }
        let unloaded = story.thread.has_children(id) && story.thread.children_of(id).is_empty();
        let retry = unloaded && story.replies_are_retry_only(id);
        story.with_thread(|thread| { if unloaded { thread.unfold(); } else { thread.activate(); } });
        if unloaded { self.load_replies(id, retry); }
    }

    /// Both first generation and regeneration need a configured provider.
    pub(crate) fn request_story_summary(&mut self) {
        if !self.configured() {
            self.open_summary_settings();
        } else if self.story.as_ref().is_some_and(Story::summary_unrequested) {
            self.start_summaries(SummaryRequest::OnDemand);
        } else {
            self.retry_summary();
        }
    }

    pub(crate) fn activate_summary(&mut self) {
        if let Some(story) = self.story.as_mut() {
            if story.summary_unrequested() {
                story.summary_open = true;
                self.request_story_summary();
            } else {
                story.toggle_summary();
            }
        }
    }

    pub(super) fn start_automatic_summary(&mut self) {
        if self.config.automatic && self.configured() {
            self.start_summaries(SummaryRequest::Automatic);
        }
    }

    pub(crate) fn retry_summary(&mut self) {
        if self.configured() {
            self.start_summaries(SummaryRequest::Regenerate);
        }
    }

    fn start_summaries(&mut self, intent: SummaryRequest) {
        let Some(story) = self.story.as_mut() else { return; };
        let replace = intent == SummaryRequest::Regenerate;
        let article = replace || matches!(story.article_summary, ArticleSummaryState::Unconfigured);
        let discussion = replace || matches!(story.summary, SummaryState::Unconfigured);
        if !article && !discussion { return; }
        story.summary_request = Some(intent);
        let request = StoryRequest { story: story.story.clone(), config: self.config.clone() };
        if replace {
            story.retry();
        } else {
            if article { story.article_summary = ArticleSummaryState::Generating { previous: None }; }
            if discussion { story.summary = SummaryState::Generating { previous: None }; }
        }
        // Opening already started both captures. A first request can use each as it lands.
        let article = match &story.article {
            _ if !article => SectionWork::Keep,
            ArticleState::Loading if !replace => SectionWork::Keep,
            ArticleState::Ready { text, partial } if story.restored_summary.as_ref().is_none_or(|s| s.article_age.is_none()) =>
                SectionWork::Summarize((text.clone(), *partial)),
            _ => SectionWork::Capture,
        };
        let discussion = match &story.discussion {
            _ if !discussion => SectionWork::Keep,
            None if !replace => SectionWork::Keep,
            Some(Ok(())) if story.restored_summary.as_ref().is_none_or(|s| s.discussion.is_none()) =>
                SectionWork::Summarize(story.current_sources.clone()),
            _ => SectionWork::Capture,
        };
        self.bridge.request_sections(self.source.clone(), request, article, discussion);
        if self.headless { self.finish_story_now(); }
    }

    /// Refresh roots and loaded replies without regenerating summaries.
    pub(crate) fn refresh_comments(&mut self) {
        let Some(story) = self.story.as_mut() else { return; };
        story.refreshing_comments = true;
        story.refresh_error = None;
        let story_id = story.id();
        let loaded = story.thread.loaded_reply_ids();
        if self.headless {
            let result = self.bridge.refresh_now(&self.source, story_id, loaded);
            self.land_comment_refresh(result);
        } else {
            self.bridge.request_refresh(self.source.clone(), story_id, loaded);
        }
    }

    pub(super) fn land_comment_refresh(&mut self, result: crate::story_io::CommentsRefreshed) -> bool {
        let Some(story) = self.story.as_mut().filter(|story| story.id() == result.story_id) else { return false; };
        story.land_refresh(result);
        true
    }
}
