//! Kitty graphics protocol output.

use base64::{Engine, engine::general_purpose::STANDARD};
use flate2::{Compression, write::ZlibEncoder};
use std::io::{self, Write};

const IMAGE_ID: u32 = 1;

/// True if the environment looks like a terminal with kitty graphics support.
pub fn supported() -> bool {
    let var = |name: &str| std::env::var(name).unwrap_or_default().to_lowercase();
    let term = var("TERM");
    let program = var("TERM_PROGRAM");
    term.contains("kitty")
        || term.contains("ghostty")
        || program.contains("ghostty")
        || program.contains("wezterm")
        || !var("KITTY_WINDOW_ID").is_empty()
        || !var("GHOSTTY_RESOURCES_DIR").is_empty()
        || !var("KONSOLE_VERSION").is_empty()
}

/// Draw an RGB image with its top-left corner at cell (`col`, `row`),
/// covering `cols` x `rows` cells. Replaces the previously drawn image.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    out: &mut impl Write,
    rgb: &[u8],
    w: usize,
    h: usize,
    col: u16,
    row: u16,
    cols: u16,
    rows: u16,
) -> io::Result<()> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(rgb)?;
    let payload = STANDARD.encode(encoder.finish()?);

    let mut buf = Vec::with_capacity(payload.len() + 256);
    // Synchronized update + saved cursor, so the swap does not flicker and the
    // text cursor stays in the input box.
    write!(buf, "\x1b[?2026h\x1b7\x1b[{};{}H", row + 1, col + 1)?;
    let mut chunks = payload.as_bytes().chunks(4096).peekable();
    let mut first = true;
    while let Some(chunk) = chunks.next() {
        let more = u8::from(chunks.peek().is_some());
        if first {
            write!(
                buf,
                "\x1b_Ga=T,f=24,o=z,s={w},v={h},i={IMAGE_ID},p=1,c={cols},r={rows},C=1,q=2,m={more};"
            )?;
            first = false;
        } else {
            write!(buf, "\x1b_Gm={more};")?;
        }
        buf.extend_from_slice(chunk);
        buf.extend_from_slice(b"\x1b\\");
    }
    buf.extend_from_slice(b"\x1b8\x1b[?2026l");
    out.write_all(&buf)?;
    out.flush()
}

/// Remove the image from the screen and free it.
pub fn clear(out: &mut impl Write) -> io::Result<()> {
    write!(out, "\x1b_Ga=d,d=I,i={IMAGE_ID},q=2;\x1b\\")?;
    out.flush()
}
