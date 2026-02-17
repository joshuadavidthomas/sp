//! Block-character "big text" renderer.
//!
//! Renders text using a 3×5 pixel font with half-block characters (`▀`, `▄`, `█`).
//! Each glyph is 3 columns × 5 rows of on/off pixels, packed into 3 terminal
//! rows using half-block rendering (2 pixel rows per terminal row).
//!
//! The font covers uppercase letters, digits 0-9, and a handful of
//! punctuation characters. Lowercase input is uppercased automatically.
//! Unknown characters render as blank space (3 columns of nothing).

use ftui::PackedRgba;
use ftui::render::cell::Cell;
use ftui::render::frame::Frame;

/// Width of each glyph in terminal columns (3 glyph + 1 gap).
const GLYPH_ADVANCE: u16 = 4;

/// Height of big text in terminal rows (5 pixel rows → 3 terminal rows).
pub const BIG_TEXT_HEIGHT: u16 = 3;

/// Look up the 3×5 bitmap for a character.
///
/// Returns `[row0, row1, row2, row3, row4]` where each `u8` encodes
/// 3 columns as the top 3 bits: `0b100` = left, `0b010` = center,
/// `0b001` = right.
fn glyph(ch: char) -> [u8; 5] {
    match ch.to_ascii_uppercase() {
        'A' => [0b010, 0b101, 0b111, 0b101, 0b101],
        'B' => [0b110, 0b101, 0b110, 0b101, 0b110],
        'C' => [0b011, 0b100, 0b100, 0b100, 0b011],
        'D' => [0b110, 0b101, 0b101, 0b101, 0b110],
        'E' => [0b111, 0b100, 0b110, 0b100, 0b111],
        'F' => [0b111, 0b100, 0b110, 0b100, 0b100],
        'G' => [0b011, 0b100, 0b101, 0b101, 0b011],
        'H' => [0b101, 0b101, 0b111, 0b101, 0b101],
        'I' => [0b111, 0b010, 0b010, 0b010, 0b111],
        'J' => [0b001, 0b001, 0b001, 0b101, 0b010],
        'K' => [0b101, 0b110, 0b100, 0b110, 0b101],
        'L' => [0b100, 0b100, 0b100, 0b100, 0b111],
        'M' | 'N' => [0b101, 0b111, 0b111, 0b101, 0b101],
        'O' | '0' => [0b010, 0b101, 0b101, 0b101, 0b010],
        'P' => [0b110, 0b101, 0b110, 0b100, 0b100],
        'Q' => [0b010, 0b101, 0b101, 0b110, 0b011],
        'R' => [0b110, 0b101, 0b110, 0b101, 0b101],
        'S' => [0b011, 0b100, 0b010, 0b001, 0b110],
        'T' => [0b111, 0b010, 0b010, 0b010, 0b010],
        'U' => [0b101, 0b101, 0b101, 0b101, 0b010],
        'V' => [0b101, 0b101, 0b101, 0b010, 0b010],
        'W' => [0b101, 0b101, 0b111, 0b111, 0b101],
        'X' => [0b101, 0b101, 0b010, 0b101, 0b101],
        'Y' => [0b101, 0b101, 0b010, 0b010, 0b010],
        'Z' => [0b111, 0b001, 0b010, 0b100, 0b111],
        '1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        '2' => [0b110, 0b001, 0b010, 0b100, 0b111],
        '3' => [0b110, 0b001, 0b010, 0b001, 0b110],
        '4' => [0b101, 0b101, 0b111, 0b001, 0b001],
        '5' => [0b111, 0b100, 0b110, 0b001, 0b110],
        '6' => [0b011, 0b100, 0b110, 0b101, 0b010],
        '7' => [0b111, 0b001, 0b010, 0b010, 0b010],
        '8' => [0b010, 0b101, 0b010, 0b101, 0b010],
        '9' => [0b010, 0b101, 0b011, 0b001, 0b110],
        '!' => [0b010, 0b010, 0b010, 0b000, 0b010],
        '?' => [0b110, 0b001, 0b010, 0b000, 0b010],
        '-' => [0b000, 0b000, 0b111, 0b000, 0b000],
        '\'' => [0b010, 0b010, 0b000, 0b000, 0b000],
        '.' => [0b000, 0b000, 0b000, 0b000, 0b010],
        ',' => [0b000, 0b000, 0b000, 0b010, 0b100],
        ':' => [0b000, 0b010, 0b000, 0b010, 0b000],
        '(' => [0b010, 0b100, 0b100, 0b100, 0b010],
        ')' => [0b010, 0b001, 0b001, 0b001, 0b010],
        '&' => [0b010, 0b101, 0b010, 0b101, 0b011],
        _ => [0b000, 0b000, 0b000, 0b000, 0b000],
    }
}

/// Compute the terminal width that `text` would occupy in big text.
///
/// Each character is 3 columns wide with a 1-column gap, except the
/// last character which has no trailing gap.
#[must_use]
#[allow(dead_code)] // Used by tests and future callers.
pub(crate) fn big_text_width(text: &str) -> u16 {
    let count = text.chars().count();
    if count == 0 {
        return 0;
    }
    #[allow(clippy::cast_possible_truncation)]
    let w = (count as u16) * GLYPH_ADVANCE;
    // Remove the trailing gap from the last character.
    w.saturating_sub(1)
}

/// Render big text at `(x, y)` using half-block characters.
///
/// Writes directly to the frame buffer. The text occupies
/// [`BIG_TEXT_HEIGHT`] terminal rows and [`big_text_width`]`(text)` columns.
///
/// `bg` is the background color behind the glyphs.
#[allow(dead_code, clippy::cast_possible_truncation)]
pub(crate) fn render(
    text: &str,
    x: u16,
    y: u16,
    fg: PackedRgba,
    bg: PackedRgba,
    frame: &mut Frame,
) {
    let mut cx = x;
    for ch in text.chars() {
        let g = glyph(ch);
        // 5 pixel rows → 3 terminal rows (row pairs: 0+1, 2+3, 4+blank)
        for term_row in 0..BIG_TEXT_HEIGHT {
            let top_row = (term_row * 2) as usize;
            let bot_row = top_row + 1;
            for col in 0..3_u16 {
                let bit = 0b100 >> col;
                let top_on = g.get(top_row).is_some_and(|r| r & bit != 0);
                let bot_on = g.get(bot_row).is_some_and(|r| r & bit != 0);

                let cell_x = cx + col;
                let cell_y = y + term_row;

                // Bounds check — don't write outside the frame.
                if cell_x >= frame.width() || cell_y >= frame.height() {
                    continue;
                }

                let (ch_out, fg_out, bg_out) = match (top_on, bot_on) {
                    (true, true) => ('█', fg, bg),
                    (true, false) => ('▀', fg, bg),
                    (false, true) => ('▄', fg, bg),
                    (false, false) => (' ', bg, bg),
                };
                frame.buffer.set(
                    cell_x,
                    cell_y,
                    Cell::from_char(ch_out).with_fg(fg_out).with_bg(bg_out),
                );
            }
        }
        cx += GLYPH_ADVANCE;
    }
}

/// Render big text truncated to fit within `max_width` columns.
///
/// If the full text is wider than `max_width`, characters are dropped
/// from the end (no ellipsis — block glyphs don't have one).
/// Returns the actual width rendered.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn render_truncated(
    text: &str,
    x: u16,
    y: u16,
    max_width: u16,
    fg: PackedRgba,
    bg: PackedRgba,
    frame: &mut Frame,
) -> u16 {
    let mut cx = x;
    for ch in text.chars() {
        // Each glyph is 3 cols; we need at least 3 cols to render it.
        if cx + 3 > x + max_width {
            break;
        }
        let g = glyph(ch);
        for term_row in 0..BIG_TEXT_HEIGHT {
            let top_row = (term_row * 2) as usize;
            let bot_row = top_row + 1;
            for col in 0..3_u16 {
                let bit = 0b100 >> col;
                let top_on = g.get(top_row).is_some_and(|r| r & bit != 0);
                let bot_on = g.get(bot_row).is_some_and(|r| r & bit != 0);

                let cell_x = cx + col;
                let cell_y = y + term_row;

                if cell_x >= frame.width() || cell_y >= frame.height() {
                    continue;
                }

                let (ch_out, fg_out, bg_out) = match (top_on, bot_on) {
                    (true, true) => ('█', fg, bg),
                    (true, false) => ('▀', fg, bg),
                    (false, true) => ('▄', fg, bg),
                    (false, false) => (' ', bg, bg),
                };
                frame.buffer.set(
                    cell_x,
                    cell_y,
                    Cell::from_char(ch_out).with_fg(fg_out).with_bg(bg_out),
                );
            }
        }
        cx += GLYPH_ADVANCE;
    }
    cx.saturating_sub(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn big_text_width_empty() {
        assert_eq!(big_text_width(""), 0);
    }

    #[test]
    fn big_text_width_single_char() {
        // 1 char = 3 cols (no trailing gap)
        assert_eq!(big_text_width("A"), 3);
    }

    #[test]
    fn big_text_width_multiple_chars() {
        // 3 chars = 3*4 - 1 = 11 cols
        assert_eq!(big_text_width("ABC"), 11);
    }

    #[test]
    fn big_text_width_with_space() {
        // Space is still a glyph (blank 3 cols)
        assert_eq!(big_text_width("A B"), 11);
    }

    #[test]
    fn glyph_uppercase_and_lowercase_same() {
        assert_eq!(glyph('a'), glyph('A'));
        assert_eq!(glyph('z'), glyph('Z'));
    }

    #[test]
    fn glyph_unknown_is_blank() {
        let blank = [0u8; 5];
        assert_eq!(glyph('~'), blank);
        assert_eq!(glyph('@'), blank);
    }

    #[test]
    fn glyph_a_has_expected_shape() {
        let a = glyph('A');
        // Row 0: .#. (center pixel on)
        assert_eq!(a[0], 0b010);
        // Row 1: #.# (left and right on)
        assert_eq!(a[1], 0b101);
        // Row 2: ### (all on)
        assert_eq!(a[2], 0b111);
    }
}
