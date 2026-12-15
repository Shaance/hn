use anyhow::Result;
use crossterm::{
    event::DisableMouseCapture,
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{backend::CrosstermBackend, Terminal};
use std::io;

pub type Screen = Terminal<CrosstermBackend<io::BufWriter<io::Stdout>>>;

pub struct TerminalSession {
    terminal: Screen,
    restored: bool,
}

impl TerminalSession {
    pub fn new() -> Result<Self> {
        enable_raw_mode()?;

        let mut stdout = io::stdout();
        if let Err(err) = execute!(
            stdout,
            EnterAlternateScreen,
            crossterm::event::EnableMouseCapture
        ) {
            let _ = disable_raw_mode();
            let _ = execute!(stdout, LeaveAlternateScreen, DisableMouseCapture);
            return Err(err.into());
        }

        // Ratatui flushes at frame boundaries. Batch a full redraw so the
        // browser's image commands don't land between fragments of a colour
        // escape sequence in stdout's small line buffer.
        let backend = CrosstermBackend::new(io::BufWriter::with_capacity(512 * 1024, stdout));
        let terminal = match Terminal::new(backend) {
            Ok(terminal) => terminal,
            Err(err) => {
                let _ = disable_raw_mode();
                let mut stdout = io::stdout();
                let _ = execute!(stdout, LeaveAlternateScreen, DisableMouseCapture);
                return Err(err.into());
            }
        };

        Ok(Self {
            terminal,
            restored: false,
        })
    }

    pub fn terminal_mut(&mut self) -> &mut Screen {
        &mut self.terminal
    }

    pub fn restore(&mut self) {
        if self.restored {
            return;
        }

        let _ = disable_raw_mode();
        let _ = execute!(
            self.terminal.backend_mut(),
            LeaveAlternateScreen,
            DisableMouseCapture
        );
        let _ = self.terminal.show_cursor();
        self.restored = true;
    }
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        self.restore();
    }
}
