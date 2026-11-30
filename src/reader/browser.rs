//! Optional terminal-browser v0.16.4 companion.
use crate::{url_open::safe_story_url, HNCLIItem};
use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::{io, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::Command,
};

const PANE_OPEN_ERROR: &str = "Could not open browser pane; O opens externally";
const UNSUPPORTED: &str = "Opened in your browser · pane needs Ghostty or Rex on macOS";
const TOO_NARROW: &str = "Opened in your browser · pane needs 110 columns";
const NOT_INSTALLED: &str = "Opened in your browser · terminal-browser not installed";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Terminal {
    Ghostty { close_shortcut: bool },
    Rex,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tab {
    Owned(i64),
    Closing(i64),
    Unowned,
}

#[derive(Clone, Debug)]
pub struct Target {
    pub socket: String,
    pub(super) identity: (u64, u64),
    pub(super) tab: Tab,
    pub story: i32,
    pub(super) terminal: Terminal,
}

impl Target {
    fn notice(&self, previous_tab_closed: bool) -> &'static str {
        match self.terminal {
            Terminal::Ghostty {
                close_shortcut: false,
            } => "Article open · reload Ghostty, then o",
            _ if !previous_tab_closed => "Article opened; previous tab could not be closed",
            Terminal::Ghostty {
                close_shortcut: true,
            } => "Article open · ⌘W closes browser",
            Terminal::Rex => "Article open · Ctrl+Q closes browser",
        }
    }

    async fn targets(&self) -> Result<Option<Value>> {
        match control(&self.socket, json!({"cmd":"targets"})).await {
            Ok(targets) => Ok((identity(&targets) == Some(self.identity)).then_some(targets)),
            Err(e) => match e.downcast_ref::<io::Error>().map(io::Error::kind) {
                Some(io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused) => Ok(None),
                _ => Err(e),
            },
        }
    }
}

fn identity(targets: &Value) -> Option<(u64, u64)> {
    Some((targets["pid"].as_u64()?, targets["startedAt"].as_u64()?))
}

fn pane_terminal(
    macos: bool,
    term: &str,
    rex_block: bool,
    width: u16,
) -> Result<Terminal, &'static str> {
    let terminal = match (macos, term, rex_block) {
        (true, "rex", true) => Terminal::Rex,
        (true, "ghostty", _) => Terminal::Ghostty {
            close_shortcut: false,
        },
        _ => return Err(UNSUPPORTED),
    };
    if width < 110 {
        return Err(TOO_NARROW);
    }
    Ok(terminal)
}

#[cfg(unix)]
async fn control(socket: &str, mut request: Value) -> Result<Value> {
    tokio::time::timeout(Duration::from_secs(5), async {
        request["id"] = json!("hn-prototype");
        let mut stream = tokio::net::UnixStream::connect(socket).await?;
        stream.write_all(format!("{request}\n").as_bytes()).await?;
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).await?;
        let response: Value = serde_json::from_str(&line)?;
        if response["ok"] != true {
            bail!("{}", response["error"]);
        }
        Ok(response["data"].clone())
    })
    .await
    .context("Browser did not respond")?
}

pub async fn open(
    story: HNCLIItem,
    existing: Option<Target>,
    focus: bool,
) -> Result<(Option<Target>, String)> {
    let url = safe_story_url(&story.url, story.id);
    // Only touch the browser this CLI created. Never adopt an unrelated pane.
    if let Some(mut target) = existing {
        if let Some(targets) = target.targets().await? {
            let tabs = targets["tabs"].as_array().context("Missing browser tabs")?;
            let owned = match target.tab {
                Tab::Owned(id) if tabs.iter().any(|tab| tab["id"].as_i64() == Some(id)) => Some(id),
                _ => None,
            };
            let mut closed = true;
            let tab = if let Some(tab) = owned.filter(|_| target.story == story.id) {
                tab
            } else {
                let result = control(&target.socket, json!({"cmd":"open-tab", "url":url})).await?;
                let tab = result["openedTab"]
                    .as_i64()
                    .context("Missing article tab")?;
                if let Some(previous) = owned {
                    closed = control(&target.socket, json!({"cmd":"close-tab", "tab":previous}))
                        .await
                        .is_ok();
                }
                target.tab = Tab::Owned(tab);
                target.story = story.id;
                tab
            };
            enable_close_shortcut(&mut target).await;
            if focus {
                control(&target.socket, json!({"cmd":"activate-tab", "tab":tab})).await?;
                focus_browser(&target).await;
            }
            let notice = target.notice(closed);
            return Ok((Some(target), notice.into()));
        }
    }
    // Rex needs REX_BLOCK to locate the pane. A multiplexer inside Rex (tmux)
    // sets its own TERM_PROGRAM, and terminal-browser then splits that instead.
    let rex_block = std::env::var_os("REX_BLOCK").is_some_and(|block| !block.is_empty());
    let width = crossterm::terminal::size().map_or(0, |(width, _)| width);
    let terminal = match pane_terminal(
        cfg!(target_os = "macos"),
        &std::env::var("TERM_PROGRAM").unwrap_or_default(),
        rex_block,
        width,
    ) {
        Ok(terminal) => terminal,
        Err(notice) => return external(&url, notice),
    };
    let mut command = Command::new("terminal-browser");
    command
        .args([
            "open",
            &url,
            "--split",
            "right",
            "--size",
            "0.6",
            "--no-merge",
        ])
        .env("DO_NOT_TRACK", "1")
        .stdin(Stdio::inherit())
        .kill_on_drop(true);
    let output = match tokio::time::timeout(Duration::from_secs(30), command.output()).await {
        Ok(Err(e)) if e.kind() == io::ErrorKind::NotFound => return external(&url, NOT_INSTALLED),
        Ok(result) => result?,
        Err(_) => bail!("Browser launch timed out; O opens externally"),
    };
    if !output.status.success() {
        bail!(PANE_OPEN_ERROR);
    }
    // A registered split can still lack pane metadata and be filtered from the
    // current-tab listing. Only the exact key from our launch is eligible.
    let listing = tokio::time::timeout(
        Duration::from_secs(15),
        Command::new("terminal-browser")
            .args(["ls", "--json", "--all"])
            .env("DO_NOT_TRACK", "1")
            .stdin(Stdio::inherit())
            .kill_on_drop(true)
            .output(),
    )
    .await
    .context(PANE_OPEN_ERROR)?
    .context(PANE_OPEN_ERROR)?;
    if !listing.status.success() {
        bail!(PANE_OPEN_ERROR);
    }
    let listing = serde_json::from_slice(&listing.stdout).context(PANE_OPEN_ERROR)?;
    let socket = resolve_socket(
        std::str::from_utf8(&output.stdout).context(PANE_OPEN_ERROR)?,
        &listing,
    )
    .context(PANE_OPEN_ERROR)?;
    let targets = control(&socket, json!({"cmd":"targets"}))
        .await
        .context(PANE_OPEN_ERROR)?;
    let tab = targets["tabs"]
        .as_array()
        .and_then(|tabs| tabs.first())
        .and_then(|tab| tab["id"].as_i64())
        .ok_or_else(|| anyhow!("Missing article tab"))?;
    let mut target = Target {
        socket,
        identity: identity(&targets).context("Missing browser identity")?,
        tab: Tab::Owned(tab),
        story: story.id,
        terminal,
    };
    enable_close_shortcut(&mut target).await;
    let notice = target.notice(true);
    Ok((Some(target), notice.into()))
}

fn resolve_socket(stdout: &str, listing: &Value) -> Option<String> {
    let key = stdout
        .trim()
        .strip_prefix("opened ")?
        .strip_suffix(" (terminal-browser ls for details)")?;
    if key.is_empty() || key.contains(char::is_whitespace) {
        return None;
    }
    let browser = listing["browsers"]
        .as_array()?
        .iter()
        .find(|browser| browser["key"].as_str() == Some(key))?;
    browser["socket"]
        .as_str()
        .filter(|socket| !socket.is_empty())
        .map(str::to_owned)
}

fn external(url: &str, notice: &str) -> Result<(Option<Target>, String)> {
    open::that(url)?;
    Ok((None, notice.into()))
}

/// Close only the article tab this CLI created. Tabs the user opened themselves
/// survive. When the article tab is the last one, `close-tab` alone would leave
/// an empty "New tab" page in the pane, so hn instead drives the browser's own
/// quit path with Ctrl+Q, the byte the Ghostty keybind sends. That shuts the
/// companion down and closes its pane cleanly. A tab that is already gone
/// (Cmd+W) counts as closed.
pub async fn close(target: Target) -> Result<Option<Target>> {
    close_with(target, close_pane).await
}

async fn close_with(
    mut target: Target,
    quit: impl AsyncFnOnce(&Target) -> Result<()>,
) -> Result<Option<Target>> {
    let Tab::Closing(id) = target.tab else {
        return Ok(Some(target));
    };
    let Some(tabs) = target.targets().await? else {
        return Ok(None);
    };
    let tabs = tabs["tabs"].as_array().context("Missing browser tabs")?;
    if tabs.iter().any(|tab| tab["id"].as_i64() == Some(id)) {
        if tabs.len() == 1 && quit(&target).await.is_ok() {
            return Ok(None);
        }
        close_tab(&target.socket, id).await?;
    }
    target.tab = Tab::Unowned;
    Ok(Some(target))
}

async fn close_tab(socket: &str, id: i64) -> Result<()> {
    match control(socket, json!({"cmd":"close-tab", "tab":id})).await {
        Ok(_) => Ok(()),
        Err(e) if e.to_string().contains("no tab") => Ok(()),
        Err(e) => Err(e),
    }
}

/// Send Ctrl+Q to run the browser's own shutdown path, as the Ghostty Cmd+W
/// keybind does.
async fn close_pane(target: &Target) -> Result<()> {
    let where_ = control(&target.socket, json!({"cmd":"where"})).await?;
    let pane = where_["pane"].as_str().context("Browser pane unknown")?;
    // Bounded because the reader waits for this close before the next open, and
    // osascript can block on a macOS Automation permission prompt.
    let output = tokio::time::timeout(
        Duration::from_secs(5),
        pane_quit_command(target.terminal, pane)
            .kill_on_drop(true)
            .output(),
    )
    .await
    .context("Terminal did not answer the close action")??;
    if !output.status.success() {
        bail!("Terminal refused the close action");
    }
    Ok(())
}

fn pane_quit_command(terminal: Terminal, pane: &str) -> Command {
    let mut command;
    if matches!(terminal, Terminal::Rex) {
        command = rex();
        command.args(["send", "-b", pane, "\u{11}"]);
    } else {
        command = Command::new("osascript");
        command.args([
            "-e",
            "on run argv",
            "-e",
            "tell application \"Ghostty\"",
            "-e",
            "set browserTerminal to first terminal whose id is item 1 of argv",
            "-e",
            // AppleScript rejects a literal \x11 in a string (syntax error
            // -2741), so build the Ctrl+Q byte at runtime instead.
            "return perform action (\"text:\" & (ASCII character 17)) on browserTerminal",
            "-e",
            "end tell",
            "-e",
            "end run",
            pane,
        ]);
    }
    command
}

/// Resolve `rex` the way terminal-browser's Rex adapter does, so the pane it
/// split is driven by the same Rex install.
fn rex() -> Command {
    match std::env::var_os("REX_BIN_DIR") {
        Some(dir) if !dir.is_empty() => Command::new(std::path::Path::new(&dir).join("rex")),
        _ => Command::new("rex"),
    }
}

async fn focus_browser(target: &Target) {
    let Ok(where_) = control(&target.socket, json!({"cmd":"where"})).await else {
        return;
    };
    let Some(pane) = where_["pane"].as_str() else {
        return;
    };
    if matches!(target.terminal, Terminal::Rex) {
        let _ = rex()
            .args(["focus", pane])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await;
        return;
    }
    // The terminal ID is an argument, never interpolated into AppleScript code.
    let _ = Command::new("osascript")
        .args([
            "-e",
            "on run argv",
            "-e",
            "tell application \"Ghostty\" to focus (first terminal whose id is item 1 of argv)",
            "-e",
            "end run",
            pane,
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await;
}

// The named table is defined in Ghostty config but activated only on our browser.
// The user reloads that config once; this integration never reloads other panes.
async fn enable_close_shortcut(target: &mut Target) {
    let Terminal::Ghostty { close_shortcut } = &mut target.terminal else {
        return;
    };
    if *close_shortcut {
        return;
    }
    let Ok(where_) = control(&target.socket, json!({"cmd":"where"})).await else {
        return;
    };
    let Some(pane) = where_["pane"].as_str() else {
        return;
    };
    let result = Command::new("osascript")
        .args([
            "-e",
            "on run argv",
            "-e",
            "tell application \"Ghostty\"",
            "-e",
            "set browserTerminal to first terminal whose id is item 1 of argv",
            "-e",
            "return perform action \"activate_key_table:hn-article\" on browserTerminal",
            "-e",
            "end tell",
            "-e",
            "end run",
            pane,
        ])
        .output()
        .await;
    *close_shortcut =
        result.is_ok_and(|output| output.status.success() && output.stdout == b"true\n");
}

#[cfg(not(unix))]
async fn control(_socket: &str, _request: Value) -> Result<Value> {
    bail!("Article pane unsupported on this platform")
}

#[cfg(all(test, unix))]
#[path = "browser_tests.rs"]
mod tests;
