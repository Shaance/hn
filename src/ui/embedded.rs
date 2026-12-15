//! Ghostty article surface. Wire format from terminal-browser v0.16.4,
//! examples/embedded. The renderer sends the image to the tty, we own placement.
use crate::ui::landscape::rgb;
use ratatui::{buffer::Buffer, layout::Rect};
use serde_json::{json, Value};

use std::{
    fs,
    io::{self, BufRead, BufReader, Write},
    os::unix::{fs::DirBuilderExt, net::UnixListener},
    process::{Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};

// The standard combining marks in Kitty's row/column encoding.
pub const MARKS: &[u32] = &[
    0x0305, 0x030d, 0x030e, 0x0310, 0x0312, 0x033d, 0x033e, 0x033f, 0x0346, 0x034a, 0x034b, 0x034c,
    0x0350, 0x0351, 0x0352, 0x0357, 0x035b, 0x0363, 0x0364, 0x0365, 0x0366, 0x0367, 0x0368, 0x0369,
    0x036a, 0x036b, 0x036c, 0x036d, 0x036e, 0x036f, 0x0483, 0x0484, 0x0485, 0x0486, 0x0487, 0x0592,
    0x0593, 0x0594, 0x0595, 0x0597, 0x0598, 0x0599, 0x059c, 0x059d, 0x059e, 0x059f, 0x05a0, 0x05a1,
    0x05a8, 0x05a9, 0x05ab, 0x05ac, 0x05af, 0x05c4, 0x0610, 0x0611, 0x0612, 0x0613, 0x0614, 0x0615,
    0x0616, 0x0617, 0x0657, 0x0658, 0x0659, 0x065a, 0x065b, 0x065d, 0x065e, 0x06d6, 0x06d7, 0x06d8,
    0x06d9, 0x06da, 0x06db, 0x06dc, 0x06df, 0x06e0, 0x06e1, 0x06e2, 0x06e4, 0x06e7, 0x06e8, 0x06eb,
    0x06ec, 0x0730, 0x0732, 0x0733, 0x0735, 0x0736, 0x073a, 0x073d, 0x073f, 0x0740, 0x0741, 0x0743,
    0x0745, 0x0747, 0x0749, 0x074a, 0x07eb, 0x07ec, 0x07ed, 0x07ee, 0x07ef, 0x07f0, 0x07f1, 0x07f3,
    0x0816, 0x0817, 0x0818, 0x0819, 0x081b, 0x081c, 0x081d, 0x081e, 0x081f, 0x0820, 0x0821, 0x0822,
    0x0823, 0x0825, 0x0826, 0x0827, 0x0829, 0x082a, 0x082b, 0x082c, 0x082d, 0x0951, 0x0953, 0x0954,
    0x0f82, 0x0f83, 0x0f86, 0x0f87, 0x135d, 0x135e, 0x135f, 0x17dd, 0x193a, 0x1a17, 0x1a75, 0x1a76,
    0x1a77, 0x1a78, 0x1a79, 0x1a7a, 0x1a7b, 0x1a7c, 0x1b6b, 0x1b6d, 0x1b6e, 0x1b6f, 0x1b70, 0x1b71,
    0x1b72, 0x1b73, 0x1cd0, 0x1cd1, 0x1cd2, 0x1cda, 0x1cdb, 0x1ce0, 0x1dc0, 0x1dc1, 0x1dc3, 0x1dc4,
    0x1dc5, 0x1dc6, 0x1dc7, 0x1dc8, 0x1dc9, 0x1dcb, 0x1dcc, 0x1dd1, 0x1dd2, 0x1dd3, 0x1dd4, 0x1dd5,
    0x1dd6, 0x1dd7, 0x1dd8, 0x1dd9, 0x1dda, 0x1ddb, 0x1ddc, 0x1ddd, 0x1dde, 0x1ddf, 0x1de0, 0x1de1,
    0x1de2, 0x1de3, 0x1de4, 0x1de5, 0x1de6, 0x1dfe, 0x20d0, 0x20d1, 0x20d4, 0x20d5, 0x20d6, 0x20d7,
    0x20db, 0x20dc, 0x20e1, 0x20e7, 0x20e9, 0x20f0, 0x2cef, 0x2cf0, 0x2cf1, 0x2de0, 0x2de1, 0x2de2,
    0x2de3, 0x2de4, 0x2de5, 0x2de6, 0x2de7, 0x2de8, 0x2de9, 0x2dea, 0x2deb, 0x2dec, 0x2ded, 0x2dee,
    0x2def, 0x2df0, 0x2df1, 0x2df2, 0x2df3, 0x2df4, 0x2df5, 0x2df6, 0x2df7, 0x2df8, 0x2df9, 0x2dfa,
    0x2dfb, 0x2dfc, 0x2dfd, 0x2dfe, 0x2dff, 0xa66f, 0xa67c, 0xa67d, 0xa6f0, 0xa6f1, 0xa8e0, 0xa8e1,
    0xa8e2, 0xa8e3, 0xa8e4, 0xa8e5, 0xa8e6, 0xa8e7, 0xa8e8, 0xa8e9, 0xa8ea, 0xa8eb, 0xa8ec, 0xa8ed,
    0xa8ee, 0xa8ef, 0xa8f0, 0xa8f1, 0xaab0, 0xaab2, 0xaab3, 0xaab7, 0xaab8, 0xaabe, 0xaabf, 0xaac1,
    0xfe20, 0xfe21, 0xfe22, 0xfe23, 0xfe24, 0xfe25, 0xfe26, 0x10a0f, 0x10a38, 0x1d185, 0x1d186,
    0x1d187, 0x1d188, 0x1d189, 0x1d1aa, 0x1d1ab, 0x1d1ac, 0x1d1ad, 0x1d242, 0x1d243, 0x1d244,
];
const IMAGE: u32 = 32412;
use std::os::unix::net::UnixStream;

struct SessionDir(std::path::PathBuf);
impl Drop for SessionDir {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.0.join("b"));
        let _ = fs::remove_dir(&self.0);
    }
}

pub struct Browser {
    tty: String,
    navigation: Option<mpsc::Receiver<bool>>,
    child: std::process::Child,
    _dir: SessionDir,
    socket: UnixListener,
    link: Option<UnixStream>,
    rx: Option<mpsc::Receiver<Value>>,
    ready: bool,
    pub placed: bool,
    pub started: Instant,
    size: Option<(u16, u16, u16, u16)>,
    cache: Buffer,
}
impl Drop for Browser {
    fn drop(&mut self) {
        if let Some(link) = self.link.take() {
            let _ = link.shutdown(std::net::Shutdown::Both);
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Browser {
    pub fn start(url: &str) -> io::Result<Self> {
        let dir = std::path::PathBuf::from("/tmp").join(format!("hn-embed-{}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&dir)?;
        let dir = SessionDir(dir);
        let path = dir.0.join("b");
        let socket = UnixListener::bind(&path)?;
        socket.set_nonblocking(true)?;
        let tty = Command::new("tty").stdin(Stdio::inherit()).output()?;
        let tty = String::from_utf8_lossy(&tty.stdout).trim().to_string();
        if !tty.starts_with("/dev/") {
            return Err(io::Error::other("Terminal unavailable"));
        }
        let child = Command::new("terminal-browser")
            .args(["open", url])
            .env("DO_NOT_TRACK", "1")
            .env("PIXEL_EMBED", &path)
            .env("PIXEL_TTY", &tty)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        Ok(Self {
            _dir: dir,
            tty,
            navigation: None,
            child,
            socket,
            link: None,
            rx: None,
            ready: false,
            placed: false,
            started: Instant::now(),
            size: None,
            cache: Buffer::empty(Rect::default()),
        })
    }
    pub fn update(&mut self, cols: u16, rows: u16, cw: u16, ch: u16) -> io::Result<bool> {
        if self.child.try_wait()?.is_some() {
            return Err(io::Error::other("Browser closed"));
        }
        if self.link.is_none() && self.started.elapsed() > Duration::from_secs(12) {
            return Err(io::ErrorKind::TimedOut.into());
        }
        if let Some(rx) = &self.navigation {
            match rx.try_recv() {
                Ok(true) => self.navigation = None,
                Err(mpsc::TryRecvError::Empty) => (),
                _ => return Err(io::Error::other("Navigation failed")),
            }
        }
        if self.link.is_none() {
            let (conn, _) = match self.socket.accept() {
                Ok(v) => v,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(false),
                Err(e) => return Err(e),
            };
            conn.set_nonblocking(false)?;
            conn.set_write_timeout(Some(Duration::from_millis(150)))?;
            let reader = BufReader::new(conn.try_clone()?);
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                for line in reader.lines().map_while(Result::ok) {
                    if let Ok(v) = serde_json::from_str::<Value>(&line) {
                        if tx.send(v).is_err() {
                            break;
                        }
                    }
                }
            });
            self.link = Some(conn);
            self.rx = Some(rx)
        }
        let mut changed = false;
        loop {
            let msg = match self.rx.as_ref().unwrap().try_recv() {
                Ok(v) => v,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(_) => return Err(io::Error::other("Connection closed")),
            };
            match msg["type"].as_str() {
                Some("join") => self.ready = true,
                Some("placed") => {
                    self.placed = true;
                    changed = true
                }
                _ => (),
            }
        }
        if !self.placed && self.started.elapsed() > Duration::from_secs(12) {
            return Err(io::ErrorKind::TimedOut.into());
        }
        if self.ready && self.size != Some((cols, rows, cw, ch)) {
            let msg = json!({"type":if self.size.is_none(){"init"}else{"size"},"cols":cols,"rows":rows,"width":cols*cw,"height":rows*ch,"cell":[cw,ch],"imageId":IMAGE,"transport":"file","focused":true,"colors":{"foreground":[247,244,236,255],"background":[21,22,28,255]}});
            writeln!(self.link.as_mut().unwrap(), "{msg}")?;
            self.size = Some((cols, rows, cw, ch));
            // The same Kitty image ID remains live through resizes. Only wait on its first placement.
            self.cache = Buffer::empty(Rect::new(0, 0, cols, rows));
            let mark = |i: u16| char::from_u32(MARKS[i as usize]).unwrap();
            for y in 0..rows {
                for x in 0..cols {
                    self.cache[(x, y)]
                        .set_symbol(&format!("\u{10eeee}{}{}", mark(y), mark(x)))
                        .set_fg(rgb(IMAGE));
                }
            }
            changed = true;
        }
        Ok(changed)
    }
    pub fn paint(&self, b: &mut Buffer, left: usize) {
        let n = self.cache.area.width as usize;
        for (y, row) in self.cache.content.chunks(n).enumerate() {
            let a = (y + 2) * b.area.width as usize + left;
            b.content[a..a + n].clone_from_slice(row)
        }
    }
    pub fn history(&mut self, forward: bool) -> io::Result<()> {
        if let Some(conn) = &mut self.link {
            let key = if forward { "]" } else { "[" };
            let msg = json!({"type":"key","kind":"press","key":key,"mods":{"ctrl":true}});
            writeln!(conn, "{msg}")?;
        }
        Ok(())
    }
    pub fn active_tab(&self) -> io::Result<(String, u64, String)> {
        let output = Command::new("terminal-browser")
            .args(["ls", "--all", "--json"])
            .output()?;
        let list: Value = serde_json::from_slice(&output.stdout)?;
        let mut panes = list
            .as_array()
            .or_else(|| list["browsers"].as_array())
            .into_iter()
            .flatten()
            .filter(|v| v["tty"] == self.tty);
        let unavailable = || io::Error::other("Article pane unavailable");
        let pane = panes
            .next()
            .filter(|_| panes.next().is_none())
            .ok_or_else(unavailable)?;
        let key = pane["key"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or_else(unavailable)?;
        let tab = pane["tabs"]
            .as_array()
            .and_then(|tabs| tabs.iter().find(|t| t["active"] == true))
            .ok_or_else(unavailable)?;
        Ok((
            key.into(),
            tab["id"].as_u64().ok_or_else(unavailable)?,
            tab["url"].as_str().unwrap_or_default().into(),
        ))
    }
    pub fn navigate(&mut self, url: reqwest::Url) -> io::Result<()> {
        let (key, tab, _) = self.active_tab()?;
        let (tx, rx) = mpsc::channel();
        self.navigation = Some(rx);
        std::thread::spawn(move || {
            // "open" creates a new tab. "goto" keeps this page in native history.
            let action = || {
                let mut cmd = Command::new("terminal-browser");
                cmd.args(["action", "--browser", &key, "--tab", &tab.to_string()])
                    .stdin(Stdio::null())
                    .stderr(Stdio::null())
                    .stdout(Stdio::null());
                cmd
            };
            let status = action().args(["--", "goto", url.as_str()]).status();
            let _ = action().arg("done").status();
            let _ = tx.send(status.is_ok_and(|s| s.success()));
        });
        Ok(())
    }
    pub fn mouse(&mut self, x: u16, y: u16, kind: &str, button: &str, n: usize) -> io::Result<()> {
        if let (Some(conn), Some((_, _, cw, ch))) = (&mut self.link, self.size) {
            let m = json!({"type":"mouse","kind":kind,"button":button,"x":x*cw+cw/2,"y":y*ch+ch/2,"mods":{"shift":false,"alt":false,"ctrl":false,"super":false}});
            for _ in 0..n {
                writeln!(conn, "{m}")?
            }
        }
        Ok(())
    }
}
