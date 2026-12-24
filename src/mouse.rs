//! Mouse reporting, with pixel-precise positions where the terminal has them.

use ratatui::crossterm::event::{DisableMouseCapture, EnableMouseCapture};
use ratatui::crossterm::execute;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use std::io::{self, Write};
use std::time::{Duration, Instant};

/// How long to wait for the terminal to answer the pixel-mode query.
const QUERY_TIMEOUT: Duration = Duration::from_millis(400);

/// Turn on mouse reporting. Returns true if positions arrive in pixels
/// (SGR-pixel mode 1016) rather than text cells.
pub fn enable(out: &mut impl Write) -> io::Result<bool> {
    execute!(out, EnableMouseCapture)?;
    let pixels = query_pixel_mode(out).unwrap_or(false);
    if !pixels {
        write!(out, "\x1b[?1016l")?;
        out.flush()?;
    }
    Ok(pixels)
}

pub fn disable(out: &mut impl Write) -> io::Result<()> {
    write!(out, "\x1b[?1016l")?;
    execute!(out, DisableMouseCapture)
}

/// Ask for pixel mode, then ask the terminal whether it took effect. The
/// query is followed by a device-attributes request, which every terminal
/// answers, so the reply has a known end even where mode 1016 is unknown.
fn query_pixel_mode(out: &mut impl Write) -> io::Result<bool> {
    // Read the reply from stdin itself: macOS cannot poll /dev/tty, and an
    // unpollable read would block and swallow the player's keystrokes.
    let tty = io::stdin();
    write!(out, "\x1b[?1016h\x1b[?1016$p\x1b[c")?;
    out.flush()?;

    let deadline = Instant::now() + QUERY_TIMEOUT;
    let mut reply = Vec::new();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        let timeout = Timespec {
            tv_sec: 0,
            tv_nsec: left.subsec_nanos().into(),
        };
        let mut fds = [PollFd::new(&tty, PollFlags::IN)];
        if poll(&mut fds, Some(&timeout))? == 0 || !fds[0].revents().contains(PollFlags::IN) {
            break;
        }
        // Unbuffered single-byte read, so nothing past the reply is taken.
        let mut byte = [0u8; 1];
        if rustix::io::read(&tty, &mut byte)? == 0 {
            break;
        }
        reply.push(byte[0]);
        if byte[0] == b'c' {
            break; // End of the device-attributes reply.
        }
    }
    // Mode report: "CSI ? 1016 ; Ps $ y" with Ps 1 = set, 3 = permanently set.
    let reply = String::from_utf8_lossy(&reply);
    Ok(reply.contains("?1016;1$y") || reply.contains("?1016;3$y"))
}
