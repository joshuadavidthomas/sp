//! Block-character "big text" renderer.
//!
//! Renders text using a variable-width pixel font with half-block characters.
//! Most glyphs are 3 columns × 5 rows; wide letters (M, W) are 4 columns.
//! Each glyph is packed into 3 terminal rows using half-block rendering
//! (2 pixel rows per terminal row).
//!
//! The font covers uppercase letters, digits 0-9, and a handful of
//! punctuation characters. Lowercase input is uppercased automatically.
//! Unknown characters render as blank space.

use ftui::PackedRgba;
use ftui::render::cell::Cell;
use ftui::render::frame::Frame;

// Half-block characters used for 2-pixel-per-cell rendering.
const FULL_BLOCK: char = '█';
const UPPER_HALF_BLOCK: char = '▀';
const LOWER_HALF_BLOCK: char = '▄';

/// Height of big text in terminal rows (5 pixel rows → 3 terminal rows).
pub const BIG_TEXT_HEIGHT: u16 = 3;

/// Inter-glyph gap in columns.
const GLYPH_GAP: u16 = 1;

/// A glyph bitmap with its width.
struct Glyph {
    /// Pixel rows (5 of them). Bits are MSB-first: for a 3-wide glyph,
    /// bit 2 = left, bit 1 = center, bit 0 = right. For a 4-wide glyph,
    /// bit 3 = leftmost, bit 0 = rightmost.
    rows: [u8; 5],
    /// Width of this glyph in pixel columns (3 or 4).
    width: u16,
}

impl Glyph {
    const fn narrow(rows: [u8; 5]) -> Self {
        Self { rows, width: 3 }
    }

    const fn wide(rows: [u8; 5]) -> Self {
        Self { rows, width: 5 }
    }
}

/// Look up the bitmap for a character.
fn glyph(ch: char) -> Glyph {
    match ch.to_ascii_uppercase() {
        'A' => Glyph::narrow([0b010, 0b101, 0b111, 0b101, 0b101]),
        'B' => Glyph::narrow([0b110, 0b101, 0b110, 0b101, 0b110]),
        'C' => Glyph::narrow([0b011, 0b100, 0b100, 0b100, 0b011]),
        'D' => Glyph::narrow([0b110, 0b101, 0b101, 0b101, 0b110]),
        'E' => Glyph::narrow([0b111, 0b100, 0b110, 0b100, 0b111]),
        'F' => Glyph::narrow([0b111, 0b100, 0b110, 0b100, 0b100]),
        'G' => Glyph::narrow([0b011, 0b100, 0b101, 0b101, 0b011]),
        'H' => Glyph::narrow([0b101, 0b101, 0b111, 0b101, 0b101]),
        'I' => Glyph::narrow([0b111, 0b010, 0b010, 0b010, 0b111]),
        'J' => Glyph::narrow([0b001, 0b001, 0b001, 0b101, 0b010]),
        'K' => Glyph::narrow([0b101, 0b110, 0b100, 0b110, 0b101]),
        'L' => Glyph::narrow([0b100, 0b100, 0b100, 0b100, 0b111]),
        'M' => Glyph::wide([0b10001, 0b11011, 0b10101, 0b10001, 0b10001]),
        'N' => Glyph::narrow([0b101, 0b111, 0b101, 0b101, 0b101]),
        'O' | '0' => Glyph::narrow([0b010, 0b101, 0b101, 0b101, 0b010]),
        'P' => Glyph::narrow([0b110, 0b101, 0b110, 0b100, 0b100]),
        'Q' => Glyph::narrow([0b010, 0b101, 0b101, 0b110, 0b011]),
        'R' => Glyph::narrow([0b110, 0b101, 0b110, 0b101, 0b101]),
        'S' => Glyph::narrow([0b011, 0b100, 0b010, 0b001, 0b110]),
        'T' => Glyph::narrow([0b111, 0b010, 0b010, 0b010, 0b010]),
        'U' => Glyph::narrow([0b101, 0b101, 0b101, 0b101, 0b010]),
        'V' => Glyph::narrow([0b101, 0b101, 0b101, 0b010, 0b010]),
        'W' => Glyph::wide([0b10001, 0b10001, 0b10101, 0b11011, 0b01010]),
        'X' => Glyph::narrow([0b101, 0b101, 0b010, 0b101, 0b101]),
        'Y' => Glyph::narrow([0b101, 0b101, 0b010, 0b010, 0b010]),
        'Z' => Glyph::narrow([0b111, 0b001, 0b010, 0b100, 0b111]),
        '1' => Glyph::narrow([0b010, 0b110, 0b010, 0b010, 0b111]),
        '2' => Glyph::narrow([0b110, 0b001, 0b010, 0b100, 0b111]),
        '3' => Glyph::narrow([0b110, 0b001, 0b010, 0b001, 0b110]),
        '4' => Glyph::narrow([0b101, 0b101, 0b111, 0b001, 0b001]),
        '5' => Glyph::narrow([0b111, 0b100, 0b110, 0b001, 0b110]),
        '6' => Glyph::narrow([0b011, 0b100, 0b110, 0b101, 0b010]),
        '7' => Glyph::narrow([0b111, 0b001, 0b010, 0b010, 0b010]),
        '8' => Glyph::narrow([0b010, 0b101, 0b010, 0b101, 0b010]),
        '9' => Glyph::narrow([0b010, 0b101, 0b011, 0b001, 0b110]),
        '!' => Glyph::narrow([0b010, 0b010, 0b010, 0b000, 0b010]),
        '?' => Glyph::narrow([0b110, 0b001, 0b010, 0b000, 0b010]),
        '-' => Glyph::narrow([0b000, 0b000, 0b111, 0b000, 0b000]),
        '\'' => Glyph::narrow([0b010, 0b010, 0b000, 0b000, 0b000]),
        '.' => Glyph::narrow([0b000, 0b000, 0b000, 0b000, 0b010]),
        ',' => Glyph::narrow([0b000, 0b000, 0b000, 0b010, 0b100]),
        ':' => Glyph::narrow([0b000, 0b010, 0b000, 0b010, 0b000]),
        '(' => Glyph::narrow([0b010, 0b100, 0b100, 0b100, 0b010]),
        ')' => Glyph::narrow([0b010, 0b001, 0b001, 0b001, 0b010]),
        '&' => Glyph::narrow([0b010, 0b101, 0b010, 0b101, 0b011]),
        _ => Glyph::narrow([0b000, 0b000, 0b000, 0b000, 0b000]),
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
    frame: &mut Frame,
) -> u16 {
    render_truncated_inner(text, x, y, max_width, fg, false, frame)
}

/// Like [`render_truncated`], but preserves the existing cell backgrounds.
///
/// Used by the immersive layout to render big text over dimmed album art
/// without overwriting the art with transparent (terminal default) bg.
pub(crate) fn render_truncated_over(
    text: &str,
    x: u16,
    y: u16,
    max_width: u16,
    fg: PackedRgba,
    frame: &mut Frame,
) -> u16 {
    render_truncated_inner(text, x, y, max_width, fg, true, frame)
}

fn render_truncated_inner(
    text: &str,
    x: u16,
    y: u16,
    max_width: u16,
    fg: PackedRgba,
    preserve_bg: bool,
    frame: &mut Frame,
) -> u16 {
    let mut cx = x;
    for ch in text.chars() {
        let g = glyph(ch);
        let w = g.width;

        // Need at least `w` cols to render this glyph.
        if cx + w > x + max_width {
            break;
        }

        let high_bit = 1u8 << (w - 1);

        for term_row in 0..BIG_TEXT_HEIGHT {
            let top_row = (term_row * 2) as usize;
            let bot_row = top_row + 1;
            for col in 0..w {
                let bit = high_bit >> col;
                let top_on = g.rows.get(top_row).is_some_and(|r| r & bit != 0);
                let bot_on = g.rows.get(bot_row).is_some_and(|r| r & bit != 0);

                let cell_x = cx + col;
                let cell_y = y + term_row;

                if cell_x >= frame.width() || cell_y >= frame.height() {
                    continue;
                }

                // Determine the background: either preserve existing cell bg
                // (for rendering over art) or use TRANSPARENT (normal mode).
                let existing_bg = if preserve_bg {
                    frame
                        .buffer
                        .get(cell_x, cell_y)
                        .map_or(PackedRgba::TRANSPARENT, |c| c.bg)
                } else {
                    PackedRgba::TRANSPARENT
                };

                // Half-block encoding: each terminal cell has a top and bottom
                // pixel. Skip cells where both pixels are off.
                let (ch_out, fg_out, bg_out) = match (top_on, bot_on) {
                    (true, true) => (FULL_BLOCK, fg, existing_bg),
                    (true, false) => (UPPER_HALF_BLOCK, fg, existing_bg),
                    (false, true) => (LOWER_HALF_BLOCK, fg, existing_bg),
                    (false, false) => continue,
                };
                frame.buffer.set(
                    cell_x,
                    cell_y,
                    Cell::from_char(ch_out).with_fg(fg_out).with_bg(bg_out),
                );
            }
        }
        cx += w + GLYPH_GAP;
    }
    // Strip the trailing inter-glyph gap from the last character.
    let advance = cx.saturating_sub(x);
    if advance > 0 { advance - 1 } else { 0 }
}

/// Compute the terminal width that `text` would occupy in big text.
///
/// Each character is its glyph width plus a 1-column gap, except the
/// last character which has no trailing gap.
#[must_use]
#[allow(dead_code)]
pub(crate) fn big_text_width(text: &str) -> u16 {
    let mut total: u16 = 0;
    let mut count = 0u16;
    for ch in text.chars() {
        total += glyph(ch).width;
        count += 1;
    }
    if count > 0 {
        total += (count - 1) * GLYPH_GAP;
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn big_text_width_empty() {
        assert_eq!(big_text_width(""), 0);
    }

    #[test]
    fn big_text_width_single_narrow() {
        assert_eq!(big_text_width("A"), 3);
    }

    #[test]
    fn big_text_width_single_wide() {
        assert_eq!(big_text_width("W"), 5);
        assert_eq!(big_text_width("M"), 5);
    }

    #[test]
    fn big_text_width_mixed() {
        // A(3) + gap(1) + W(5) = 9
        assert_eq!(big_text_width("AW"), 9);
        // W(5) + gap(1) + I(3) + gap(1) + N(3) = 13
        assert_eq!(big_text_width("WIN"), 13);
    }

    #[test]
    fn big_text_width_narrow_string() {
        // A(3) + gap(1) + B(3) + gap(1) + C(3) = 11
        assert_eq!(big_text_width("ABC"), 11);
    }

    #[test]
    fn big_text_width_with_space() {
        // A(3) + gap(1) + space(3) + gap(1) + B(3) = 11
        assert_eq!(big_text_width("A B"), 11);
    }

    #[test]
    fn glyph_uppercase_and_lowercase_same() {
        assert_eq!(glyph('a').rows, glyph('A').rows);
        assert_eq!(glyph('z').rows, glyph('Z').rows);
    }

    #[test]
    fn glyph_unknown_is_blank() {
        assert_eq!(glyph('~').rows, [0u8; 5]);
        assert_eq!(glyph('@').rows, [0u8; 5]);
    }

    #[test]
    fn glyph_a_has_expected_shape() {
        let a = glyph('A');
        assert_eq!(a.rows[0], 0b010);
        assert_eq!(a.rows[1], 0b101);
        assert_eq!(a.rows[2], 0b111);
    }

    #[test]
    fn glyph_w_is_5_wide_and_distinct_from_h_and_v() {
        let w = glyph('W');
        let h = glyph('H');
        let v = glyph('V');
        assert_eq!(w.width, 5, "W should be 5 columns wide");
        assert_eq!(h.width, 3, "H should be 3 columns wide");
        assert_ne!(w.rows, h.rows);
        assert_ne!(w.rows, v.rows);
    }

    #[test]
    fn glyph_m_is_5_wide_and_distinct_from_n() {
        let m = glyph('M');
        let n = glyph('N');
        assert_eq!(m.width, 5, "M should be 5 columns wide");
        assert_eq!(n.width, 3, "N should be 3 columns wide");
        assert_ne!(m.rows, n.rows);
    }
}
