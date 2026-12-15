use super::*;
use anyhow::anyhow;

fn discussion(id: i32, comment: i32) -> Box<crate::app::Discussion> {
    Box::new(crate::app::Discussion {
        story: super::story_responses::test_story(id),
        comments: vec![test_comment(comment)],
        complete: true,
    })
}

#[test]
fn ignores_comments_loaded_for_inactive_story() {
    let mut app = ready_app();
    app.view_comments(2, "active story".to_string(), "https://active".to_string());
    let view_generation = app.comment_view_generation();

    handle_app_message(
        &mut app,
        AppMessage::Comments {
            story_id: 1,
            view_generation,
            result: Ok(discussion(1, 10)),
        },
    );

    assert!(matches!(app.view, View::Comments { story_id: 2, .. }));
    assert!(app.thread.is_empty());
    assert!(app.is_loading());
    assert!(app.error().is_none());
}

#[test]
fn ignores_comment_errors_after_returning_to_stories() {
    let mut app = ready_app();
    app.view_comments(1, "old story".to_string(), "https://old".to_string());
    let view_generation = app.comment_view_generation();
    app.view_stories();

    handle_app_message(
        &mut app,
        AppMessage::Comments {
            story_id: 1,
            view_generation,
            result: Err(anyhow!("late failure")),
        },
    );

    assert!(matches!(app.view, View::Stories));
    assert!(app.thread.is_empty());
    assert!(!app.is_loading());
    assert!(app.error().is_none());
}

#[test]
fn clears_active_comment_error_when_returning_to_stories() {
    let mut app = ready_app();
    app.view_comments(1, "old story".to_string(), "https://old".to_string());
    let view_generation = app.comment_view_generation();

    handle_app_message(
        &mut app,
        AppMessage::Comments {
            story_id: 1,
            view_generation,
            result: Err(anyhow!("load failed")),
        },
    );

    assert!(app.error().is_some());

    app.view_stories();

    assert!(matches!(app.view, View::Stories));
    assert!(app.error().is_none());
    assert!(!app.is_loading());
}

#[test]
fn preserves_story_error_that_arrives_while_comments_are_active() {
    let mut app = ready_app();
    let request_generation = app.next_story_request_generation();
    app.view_comments(1, "old story".to_string(), "https://old".to_string());

    handle_app_message(
        &mut app,
        AppMessage::Stories {
            story_type: StoryType::Best,
            page: 1,
            request_generation,
            result: Err(anyhow!("story fetch failed")),
        },
    );

    assert!(matches!(app.view, View::Comments { .. }));
    assert!(app.error().is_none());
    assert!(app.is_loading());

    app.view_stories();

    assert_eq!(
        app.error(),
        Some("Failed to load stories: story fetch failed")
    );
    assert!(!app.is_loading());
}

#[test]
fn ignores_comment_results_from_previous_visit_to_same_story() {
    let mut app = ready_app();
    app.view_comments(1, "first visit".to_string(), "https://story".to_string());
    let first_generation = app.comment_view_generation();
    app.view_stories();
    app.view_comments(1, "second visit".to_string(), "https://story".to_string());
    let second_generation = app.comment_view_generation();

    handle_app_message(
        &mut app,
        AppMessage::Comments {
            story_id: 1,
            view_generation: first_generation,
            result: Ok(discussion(1, 10)),
        },
    );

    assert_ne!(first_generation, second_generation);
    assert!(app.thread.is_empty());
    assert!(app.is_loading());

    handle_app_message(
        &mut app,
        AppMessage::Comments {
            story_id: 1,
            view_generation: second_generation,
            result: Ok(discussion(1, 20)),
        },
    );

    assert_eq!(app.thread.roots(), 1);
    assert_eq!(app.thread.cursor().unwrap(), 20);
    assert!(!app.is_loading());
}

#[test]
fn cached_partial_discussion_keeps_its_metadata_and_warning_until_retry() {
    let mut app = ready_app();
    let mut old = super::story_responses::test_story(1);
    old.score = 15;
    app.set_stories(vec![old]);
    let open = |app: &mut App| app.view_comments(1, "story".into(), "https://example.com".into());
    open(&mut app);
    let mut result = discussion(1, 10);
    result.complete = false;
    let view_generation = app.comment_view_generation();
    handle_app_message(
        &mut app,
        AppMessage::Comments {
            story_id: 1,
            view_generation,
            result: Ok(result),
        },
    );
    app.view_stories();
    open(&mut app);
    assert_eq!(app.discussion_story.as_ref().unwrap().score, 100);
    assert_eq!(app.thread.cursor(), Some(10));
    assert!(app.incomplete_discussion);
    let (view_generation, _) = app.begin_comment_refresh();
    handle_app_message(
        &mut app,
        AppMessage::Comments {
            story_id: 1,
            view_generation,
            result: Ok(discussion(1, 10)),
        },
    );
    assert!(!app.incomplete_discussion);
}

#[test]
fn saved_reopens_live_counts_without_rewriting_bookmarks() {
    let mut app = ready_app();
    let mut original = super::story_responses::test_story(1);
    original.score = 1;
    original.comments = Some(1);
    original.time_ago = "now".into();
    app.bookmarks.push(original.clone());
    app.set_stories_for(StoryType::Top, 1, vec![original]);
    app.view_comments(1, "story".into(), "https://example.com".into());
    app.apply_discussion(*discussion(1, 10));
    app.view_stories();
    app.show_saved_stories();
    app.view_comments(1, "story".into(), "https://example.com".into());
    assert_eq!(app.thread.cursor(), Some(10));
    let stats = |s: &crate::HNCLIItem| (s.score, s.comments, s.time_ago.clone());
    assert_eq!(
        stats(app.discussion_story.as_ref().unwrap()),
        (100, Some(10), "1h ago".into())
    );
    assert_eq!(stats(&app.bookmarks[0]), (1, Some(1), "now".into()));
}
