use super::*;
use std::sync::{Arc, Mutex};
use tokio::net::UnixListener;

const GHOSTTY: Terminal = Terminal::Ghostty {
    close_shortcut: true,
};
const IDENTITY: (u64, u64) = (42, 1000);

#[test]
fn new_pane_requires_a_supported_terminal_before_checking_width() {
    assert_eq!(
        pane_terminal(true, "ghostty", false, 109),
        Err("Opened in your browser · pane needs 110 columns")
    );
    assert_eq!(
        pane_terminal(true, "ghostty", false, 110),
        Ok(Terminal::Ghostty {
            close_shortcut: false
        })
    );
    for (macos, term, width) in [
        (true, "Apple_Terminal", 200),
        (true, "Apple_Terminal", 80),
        (true, "rex", 120),
        (false, "ghostty", 200),
    ] {
        assert_eq!(
            pane_terminal(macos, term, false, width),
            Err("Opened in your browser · pane needs Ghostty or Rex on macOS")
        );
    }
    assert_eq!(pane_terminal(true, "rex", true, 120), Ok(Terminal::Rex));
}

#[test]
fn resolves_only_the_opened_browser_key() {
    let listing = json!({
        "self": null,
        "browsers": [
            {"key": "99", "socket": "/x/unrelated.sock"},
            {"key": "4242", "socket": "/x/a.sock"},
            {"key": "_dev_ttys012", "socket": "/x/rex.sock"},
            {"key": "no-socket"}
        ]
    });
    let resolve = |key| {
        resolve_socket(
            &format!("opened {key} (terminal-browser ls for details)\n"),
            &listing,
        )
    };
    assert_eq!(resolve("4242").as_deref(), Some("/x/a.sock"));
    assert_eq!(resolve("_dev_ttys012").as_deref(), Some("/x/rex.sock"));
    assert_eq!(resolve("7"), None);
    assert_eq!(resolve("no-socket"), None);
}

#[test]
fn rex_quit_targets_the_block_with_a_raw_control_byte() {
    let command = pane_quit_command(Terminal::Rex, "block:article");
    let command = command.as_std();
    // REX_BIN_DIR, when Rex sets it, makes this an absolute path to `rex`.
    assert_eq!(
        std::path::Path::new(command.get_program()).file_name(),
        Some(std::ffi::OsStr::new("rex"))
    );
    assert_eq!(
        command.get_args().collect::<Vec<_>>(),
        ["send", "-b", "block:article", "\u{11}"]
    );
}

#[tokio::test]
async fn same_story_focus_retains_tab_and_changed_story_replaces_only_owned_tab() {
    let path = std::env::temp_dir().join(format!("hn-browser-{}.sock", std::process::id()));
    let listener = UnixListener::bind(&path).unwrap();
    let requests = Arc::new(Mutex::new(Vec::<Value>::new()));
    let tabs = Arc::new(Mutex::new(vec![10_i64, 99]));
    let log = requests.clone();
    let browser_tabs = tabs.clone();
    let task = tokio::spawn(async move {
        let mut next = 11;
        loop {
            let (stream, _) = listener.accept().await.unwrap();
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            reader.read_line(&mut line).await.unwrap();
            let request: Value = serde_json::from_str(&line).unwrap();
            log.lock().unwrap().push(request.clone());
            let data = match request["cmd"].as_str().unwrap() {
                "targets" => {
                    json!({"pid": IDENTITY.0, "startedAt": IDENTITY.1, "tabs":browser_tabs.lock().unwrap().iter().map(|id|json!({"id":id})).collect::<Vec<_>>()})
                }
                "activate-tab" => {
                    assert!(browser_tabs
                        .lock()
                        .unwrap()
                        .contains(&request["tab"].as_i64().unwrap()));
                    json!({})
                }
                "where" => json!({}), // No native UI operation in this protocol-boundary test.
                "open-tab" => {
                    let id = next;
                    next += 1;
                    browser_tabs.lock().unwrap().push(id);
                    json!({"openedTab":id})
                }
                "close-tab" => {
                    browser_tabs
                        .lock()
                        .unwrap()
                        .retain(|id| Some(*id) != request["tab"].as_i64());
                    json!({})
                }
                _ => panic!("unexpected request"),
            };
            let response = json!({"id":request["id"],"ok":true,"data":data});
            reader
                .get_mut()
                .write_all(format!("{response}\n").as_bytes())
                .await
                .unwrap();
        }
    });
    let target = Target {
        socket: path.to_str().unwrap().into(),
        identity: IDENTITY,
        tab: Tab::Owned(10),
        story: 1,
        terminal: Terminal::Rex,
    };
    let (target, _) = open(crate::reader::tests::story(1), Some(target), true)
        .await
        .unwrap();
    assert_eq!(target.as_ref().unwrap().tab, Tab::Owned(10));
    assert_eq!(*tabs.lock().unwrap(), vec![10, 99]);
    assert_eq!(
        requests
            .lock()
            .unwrap()
            .iter()
            .map(|r| r["cmd"].as_str().unwrap())
            .collect::<Vec<_>>(),
        vec!["targets", "activate-tab", "where"]
    );
    requests.lock().unwrap().clear();
    let (target, _) = open(crate::reader::tests::story(1), target, false)
        .await
        .unwrap();
    assert_eq!(
        requests.lock().unwrap().len(),
        1,
        "comments-only revisit must not navigate or focus"
    );
    requests.lock().unwrap().clear();
    let (target, _) = open(crate::reader::tests::story(2), target, false)
        .await
        .unwrap();
    assert_eq!(target.as_ref().unwrap().tab, Tab::Owned(11));
    assert_eq!(*tabs.lock().unwrap(), vec![99, 11]);
    assert_eq!(
        requests
            .lock()
            .unwrap()
            .iter()
            .map(|r| r["cmd"].as_str().unwrap())
            .collect::<Vec<_>>(),
        vec!["targets", "open-tab", "close-tab"]
    );
    // A user-closed owned tab must not cause an unrelated tab to be closed.
    tabs.lock().unwrap().retain(|id| *id != 11);
    requests.lock().unwrap().clear();
    let (target, _) = open(crate::reader::tests::story(2), target, false)
        .await
        .unwrap();
    assert_eq!(target.as_ref().unwrap().tab, Tab::Owned(12));
    assert_eq!(*tabs.lock().unwrap(), vec![99, 12]);
    assert_eq!(
        requests
            .lock()
            .unwrap()
            .iter()
            .map(|r| r["cmd"].as_str().unwrap())
            .collect::<Vec<_>>(),
        vec!["targets", "open-tab"]
    );

    let mut reader = crate::reader::tests::ready();
    reader.browser = target;
    requests.lock().unwrap().clear();
    assert!(reader.key(crossterm::event::KeyCode::Esc));
    assert!(!reader.has_browser());
    let story = crate::reader::tests::story(3);
    reader.open(story.clone());
    reader.read_original(story, true);
    assert!(
        reader.desired_browser.is_some(),
        "open must wait for close completion"
    );
    tokio::time::timeout(Duration::from_secs(2), async {
        while reader.browser_busy {
            reader.poll();
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let target = reader.browser.as_ref().unwrap();
    assert_eq!(target.tab, Tab::Owned(13));
    assert_eq!(
        reader.browser_notice,
        "Article open · Ctrl+Q closes browser"
    );
    assert_eq!(*tabs.lock().unwrap(), vec![99, 13]);
    assert_eq!(
        logged(&requests),
        [
            ("targets", None),
            ("close-tab", Some(12)),
            ("targets", None),
            ("open-tab", None),
            ("activate-tab", Some(13)),
            ("where", None)
        ]
        .map(|(cmd, tab)| (cmd.to_owned(), tab))
    );

    // Even the same PID can host a different pane session.
    let mut stale = target.clone();
    stale.identity.1 += 1;
    assert!(stale.targets().await.unwrap().is_none());
    task.abort();
    let _ = task.await;
    assert!(target.targets().await.unwrap().is_none()); // Stale socket entry, refused connection.
    std::fs::remove_file(path).unwrap();
    assert!(target.targets().await.unwrap().is_none());
}

fn spawn_close_mock(
    name: &str,
    tabs: Value,
) -> (
    std::path::PathBuf,
    Arc<Mutex<Vec<Value>>>,
    tokio::task::JoinHandle<()>,
) {
    let path = std::env::temp_dir().join(format!("hn-browser-{name}-{}.sock", std::process::id()));
    let listener = UnixListener::bind(&path).unwrap();
    let requests = Arc::new(Mutex::new(Vec::<Value>::new()));
    let log = requests.clone();
    let task = tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                break;
            };
            let tabs = tabs.clone();
            let log = log.clone();
            tokio::spawn(async move {
                let mut reader = BufReader::new(stream);
                let mut line = String::new();
                reader.read_line(&mut line).await.unwrap();
                let request: Value = serde_json::from_str(&line).unwrap();
                log.lock().unwrap().push(request.clone());
                let response = match request["cmd"].as_str().unwrap() {
                    "targets" => {
                        json!({"id":request["id"],"ok":true,"data":{"pid": IDENTITY.0, "startedAt": IDENTITY.1, "tabs":tabs}})
                    }
                    "where" => json!({"id":request["id"],"ok":true,"data":{"pane":null}}),
                    "close-tab" if request["tab"].as_i64() == Some(10) => {
                        json!({"id":request["id"],"ok":true,"data":{}})
                    }
                    "close-tab" => {
                        json!({"id":request["id"],"ok":false,"error":format!("no tab {}", request["tab"])})
                    }
                    other => {
                        json!({"id":request["id"],"ok":false,"error":format!("unknown command {other}")})
                    }
                };
                reader
                    .get_mut()
                    .write_all(format!("{response}\n").as_bytes())
                    .await
                    .unwrap();
            });
        }
    });
    (path, requests, task)
}

fn logged(requests: &Arc<Mutex<Vec<Value>>>) -> Vec<(String, Option<i64>)> {
    requests
        .lock()
        .unwrap()
        .iter()
        .map(|r| (r["cmd"].as_str().unwrap().to_owned(), r["tab"].as_i64()))
        .collect()
}

#[tokio::test]
async fn close_closes_only_the_owned_tab_when_other_tabs_remain() {
    let (path, requests, task) = spawn_close_mock("multi", json!([{"id":10},{"id":11}]));
    let target = Target {
        socket: path.to_str().unwrap().into(),
        identity: IDENTITY,
        tab: Tab::Closing(10),
        story: 1,
        terminal: GHOSTTY,
    };
    assert_eq!(close(target).await.unwrap().unwrap().tab, Tab::Unowned);
    // With other tabs present the pane must stay, so only the owned tab closes
    // and the pane is never driven towards shutdown.
    assert_eq!(
        logged(&requests),
        vec![
            ("targets".to_owned(), None),
            ("close-tab".to_owned(), Some(10))
        ]
    );
    task.abort();
    std::fs::remove_file(path).unwrap();
}

#[tokio::test]
async fn close_treats_an_already_gone_tab_as_closed() {
    let (path, requests, task) = spawn_close_mock("gone", json!([{"id":11}]));
    let target = Target {
        socket: path.to_str().unwrap().into(),
        identity: IDENTITY,
        tab: Tab::Closing(10),
        story: 1,
        terminal: GHOSTTY,
    };
    // The user may already have closed the tab with Cmd+W; that is the goal state.
    assert_eq!(close(target).await.unwrap().unwrap().tab, Tab::Unowned);
    assert_eq!(logged(&requests), vec![("targets".to_owned(), None)]);
    task.abort();
    std::fs::remove_file(path).unwrap();
}

#[tokio::test]
async fn close_on_the_last_tab_still_closes_it_when_the_pane_cannot_be_driven() {
    let (path, requests, task) = spawn_close_mock("last", json!([{"id":10}]));
    let target = Target {
        socket: path.to_str().unwrap().into(),
        identity: IDENTITY,
        tab: Tab::Closing(10),
        story: 1,
        terminal: GHOSTTY,
    };
    // Without a pane ID, hn cannot send Ctrl+Q and falls back to closing the tab.
    assert_eq!(
        close(target.clone()).await.unwrap().unwrap().tab,
        Tab::Unowned
    );
    let cmds = logged(&requests);
    assert_eq!(cmds.first().unwrap().0, "targets");
    assert!(
        cmds.contains(&("close-tab".to_owned(), Some(10))),
        "the owned tab must still be closed, got {cmds:?}"
    );
    assert!(close_with(target, async |_| Ok(()))
        .await
        .unwrap()
        .is_none());
    task.abort();
    std::fs::remove_file(path).unwrap();
}
