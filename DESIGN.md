# Design Decisions from Phase 4.5.0 Prototypes

Findings from throwaway prototypes in `crates/sp-tui/examples/proto_*.rs`.
These inform the permanent implementation starting at Phase 4.5.1.

## Layout

- **Borderless wins.** No bordered boxes. Whitespace, contrast, and color do
  the work. Borders are crutches.
- **Side-by-side ~40/60 split** is the primary now-playing layout. Art left,
  metadata right. 30/70 squishes the art too much.
- **Stacked layout** (art above, metadata below, centered) works well as an
  alternative, especially for narrow terminals.
- **Art background** (full-width art with metadata overlay) is a viable
  third layout for a more immersive mode.

## Track Lists

- **Tables, not flat lists.** Flat lists are noisy. Columnar layout with
  `#`, title (bold), artist (gray), album (dim italic), duration.
- **Search results: separate tables per type.** Tracks get 5 columns,
  albums get 4 (name, artist, year, tracks), artists get 2 (name, genre).
  One mixed table is confusing.
- **Tab cycles focus** between search result sections.
- **Art sidebar follows selection** — thumbnail updates on j/k to reflect
  the highlighted item's album art.
- **Inline art in table rows** (half-block micro-thumbnails) is a stretch
  goal. Looks good with fake color data. Needs real album art testing to
  see if 4×6 pixels has any fidelity. Nice-to-have, not critical path.
  If used, text columns need vertical centering (`vcenter` pattern).
- **Scrollbar on every scrollable list.**

## Overlays

- **Search is Cmd+K / Spotlight style** — upper third of screen, dimmed
  backdrop, "invoke, type, pick, gone." Not a full-screen view switch.
- **Device picker** is a centered compact overlay.
- **Key capture in overlays** — when an overlay is open, letter keys go to
  the overlay (typing `q` types `q`, doesn't quit). Escape closes. This
  requires dispatching keys based on overlay state in `update()`, not in
  `From<Event>`.
- **Cursor hidden** when no text input is active.

## Toasts

- **Leveled:** info (blue), success (green), warning (yellow), danger (red).
- **Anatomy:** colored `▌` left edge + bold single-char prefix (`i`, `·`,
  `!`, `×`) + bold title + word-wrapped body in muted text.
- **Consistent width** (40 chars), with horizontal and vertical padding.
- **Fade-to-background dissolve:** entire toast (bg, edge, text) blends
  into screen background. ~3.4s visible, ~0.32s fade. The background must
  fade too — fading only text while the box stays solid looks like a pop.
- **Stacking:** multiple toasts stack upward from bottom-right.

## Typography

- **No variable font sizes in terminals.** We have: bold, italic, dim,
  underline, strikethrough, and color.
- **Color-as-weight hierarchy** is the primary tool:
  - `WHITE + BOLD` = primary (track names, headers)
  - `BRIGHT` = secondary emphasis
  - `SECONDARY (gray)` = supporting text (artists)
  - `MUTED` = metadata (timestamps, durations)
  - `DIM` = de-emphasized (help text, separators)
  - `GREEN + BOLD` = accent (now playing indicator)
- **Spacing creates emphasis.** Generous padding around important elements
  makes them feel bigger. Tight stacking feels like a log file.
- **Block-character big text** (3×5 pixel glyphs rendered with `▀▄█`)
  works for the now-playing track title. Gets cheesy if overused. One big
  title per screen max.

## Visualization

- **Spectrum EQ bars:** 32 thick bars with gaps, not one-per-column.
  Each bar bounces independently (seeded oscillation, no spatial wave).
  Color gradient green→bright from bottom to top. Fast attack, slow decay.
- **Standing waveform:** `sin(spatial) × sin(temporal)` — nodes stay fixed,
  antinodes breathe. Braille canvas (2×4 dots per cell). Will improve
  dramatically with real audio data.
- **Sparkline** (▁▂▃▄▅▆▇█) is good for compact inline spectrum.
- **Plasma** backdrop is fun but use case is unclear. Maybe behind
  now-playing as a mood effect, very subtle.

## Glyphs and Icons

- **No emoji.** Terminal-native glyphs only: `▸`, `♪`, `◦`, `▌`, `×`, `!`,
  `·`, `▶`, `⟨⟨`, `⟩⟩`, `━`, `●`, `▓`, `░`. These render consistently
  across terminals.

## Player Layouts

Two now-playing layouts:

- **Full (default):** Big block title → artist · album → sparkline →
  progress with controls → waveform filling remaining space. The workhorse.
- **Immersive:** Big block title centered vertically over full-screen art
  background, artist · album below, progress + controls below that.
  Maximum whitespace, dramatic. Combines the centered minimal layout with
  the art background from the now-playing prototype.

The compact layout (normal-size title, "Now Playing" heading, track meta
underneath, progress + sparkline) is a good **persistent bottom bar** or
**mini-player** — not a standalone view but a component that's always
visible while browsing track lists.

## What We Skipped

- Color-from-art tinting — deferred to theme engine (4.5.1), where we'll
  extract dominant colors from actual album art and use them to override
  accent colors dynamically.
- Theme switching prototype — the theme engine itself will be the
  prototype. Build it, wire it up, and test live switching then.
