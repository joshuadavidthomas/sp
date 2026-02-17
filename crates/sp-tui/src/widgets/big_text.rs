//! Block-character "big text" renderer.
//!
//! Renders text using a 3×5 pixel font with half-block characters.
//! Each glyph is 3 columns × 5 rows of on/off pixels, packed into 3 terminal
//! rows using half-block rendering (2 pixel rows per terminal row).
//!
//! The font covers uppercase letters, digits 0-9, and a handful of
//! punctuation characters. Lowercase input is uppercased automatically.
//! Unknown characters render as blank space (3 columns of nothing).

use ftui::PackedRgba;
use ftui::render::cell::Cell;
use ftui::render::frame::Frame;

// Half-block characters used for 2-pixel-per-cell rendering.
const FULL_BLOCK: char = '█';
const UPPER_HALF_BLOCK: char = '▀';
const LOWER_HALF_BLOCK: char = '▄';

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
        //       M: top corners, fill row 1, middle col row 2, then straight down
        'M' => [0b101, 0b111, 0b111, 0b101, 0b101],
        //       N: top corners, left+all row 1, both+right row 2, then straight down
        'N' => [0b101, 0b111, 0b101, 0b101, 0b101],
        'O' | '0' => [0b010, 0b101, 0b101, 0b101, 0b010],
        'P' => [0b110, 0b101, 0b110, 0b100, 0b100],
        'Q' => [0b010, 0b101, 0b101, 0b110, 0b011],
        'R' => [0b110, 0b101, 0b110, 0b101, 0b101],
        'S' => [0b011, 0b100, 0b010, 0b001, 0b110],
        'T' => [0b111, 0b010, 0b010, 0b010, 0b010],
        'U' => [0b101, 0b101, 0b101, 0b101, 0b010],
        'V' => [0b101, 0b101, 0b101, 0b010, 0b010],
        'W' => [0b101, 0b101, 0b101, 0b111, 0b010],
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

/// Render big text truncated to fit within `max_width` columns.
///
/// If the full text is wider than `max_width`, characters are dropped
/// from the end (no ellipsis — block glyphs don't have one).
/// Returns the actual width rendered.
///
/// Uses transparent backgrounds so the big text composites cleanly over
/// whatever is already rendered (the terminal's native background, or
/// the theme's fill if explicitly painted earlier).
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

                // Half-block encoding: each terminal cell has a top and bottom
                // pixel. We use fg for "on" pixels, bg for "on" pixels that
                // share a cell with an "off" pixel, and TRANSPARENT for cells
                // where both pixels are off (leave the existing background).
                let transparent = PackedRgba::TRANSPARENT;
                let (ch_out, fg_out, bg_out) = match (top_on, bot_on) {
                    (true, true) => (FULL_BLOCK, fg, transparent),
                    (true, false) => (UPPER_HALF_BLOCK, fg, bg),
                    (false, true) => (LOWER_HALF_BLOCK, fg, bg),
                    (false, false) => continue, // leave cell untouched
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
    // Strip the trailing inter-glyph gap from the last character so the
    // return value matches the visual footprint, not cursor advance.
    let advance = cx.saturating_sub(x);
    if advance > 0 { advance - 1 } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Compute the terminal width that `text` would occupy in big text.
    ///
    /// Each character is 3 columns wide with a 1-column gap, except the
    /// last character which has no trailing gap.
    fn big_text_width(text: &str) -> u16 {
        let count = text.chars().count();
        if count == 0 {
            return 0;
        }
        #[allow(clippy::cast_possible_truncation)]
        let w = (count as u16) * GLYPH_ADVANCE;
        w.saturating_sub(1)
    }

    #[test]
    fn big_text_width_empty() {
        assert_eq!(big_text_width(""), 0);
    }

    #[test]
    fn big_text_width_single_char() {
        assert_eq!(big_text_width("A"), 3);
    }

    #[test]
    fn big_text_width_multiple_chars() {
        assert_eq!(big_text_width("ABC"), 11);
    }

    #[test]
    fn big_text_width_with_space() {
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
        assert_eq!(a[0], 0b010);
        assert_eq!(a[1], 0b101);
        assert_eq!(a[2], 0b111);
    }

    #[test]
    fn glyph_m_and_n_are_distinct() {
        let m = glyph('M');
        let n = glyph('N');
        assert_ne!(m, n, "M and N should have distinct glyphs");
        // M has filled middle rows (the "bridge" of the M)
        assert_eq!(m[2], 0b111);
        // N does not fill the middle row
        assert_eq!(n[2], 0b101);
    }
}
