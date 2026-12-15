//! UI rendering module

#[cfg(unix)]
pub(crate) mod article;
#[cfg(unix)]
mod balloon;
pub mod comments;
#[cfg(unix)]
mod embedded;
pub(crate) mod landscape;
pub mod links;
pub(crate) mod preview;
pub mod stories;
#[cfg(test)]
mod ui_tests;
pub mod widgets;
pub(crate) mod workspace;

use crate::app::{App, View};
use ratatui::Frame;

/// Render the application UI
pub fn render(f: &mut Frame, app: &mut App, tick: usize) {
    let area = f.area();
    f.buffer_mut().set_style(area, app.theme().canvas());
    match &app.view {
        View::Stories => stories::render(f, app, tick),
        View::Comments { .. } => comments::render(f, app, tick),
    }
}
