//! Benchmarks for the TUI render hot path.
//!
//! These measure the isolated costs that add up every frame at ~60fps.
//! A 16ms budget means anything over ~1ms here is a significant chunk.

use criterion::Criterion;
use criterion::black_box;
use criterion::criterion_group;
use criterion::criterion_main;
use ftui::layout::Constraint;
use ftui::layout::Flex;
use ftui::layout::Rect;
use ftui::text::Line;
use ftui::text::Span;
use ftui::widgets::Widget;
use ftui::widgets::block::Block;
use ftui::widgets::borders::BorderType;
use ftui::widgets::borders::Borders;
use ftui::widgets::paragraph::Paragraph;
use ftui_extras::canvas::CanvasRef;
use ftui_extras::canvas::Mode;
use ftui_extras::canvas::Painter;

fn make_frame(w: u16, h: u16) -> ftui::render::frame::Frame<'static> {
    let pool = Box::leak(Box::new(ftui::render::grapheme_pool::GraphemePool::new()));
    ftui::render::frame::Frame::new(w, h, pool)
}

// The now-playing view builds this every frame
fn bench_flex_layout(c: &mut Criterion) {
    let area = Rect::new(1, 1, 78, 22);

    c.bench_function("flex_7_constraints", |b| {
        b.iter(|| {
            let chunks = Flex::vertical()
                .constraints(black_box([
                    Constraint::Fixed(3),
                    Constraint::Fixed(1),
                    Constraint::Fixed(1),
                    Constraint::Fixed(1),
                    Constraint::Fixed(1),
                    Constraint::Min(4),
                    Constraint::Fixed(1),
                ]))
                .split(black_box(area));
            black_box(chunks)
        });
    });

    c.bench_function("flex_3_constraints", |b| {
        b.iter(|| {
            let chunks = Flex::vertical()
                .constraints(black_box([
                    Constraint::Fixed(1),
                    Constraint::Fixed(1),
                    Constraint::Fixed(1),
                ]))
                .split(black_box(area));
            black_box(chunks)
        });
    });
}

// Painter::clear() memsets both pixels and colors buffers
fn bench_painter_clear(c: &mut Criterion) {
    let area = Rect::new(0, 0, 80, 10);
    let mut painter = Painter::for_area(area, Mode::Braille);
    let (pw, ph) = painter.size();

    c.bench_function(&format!("painter_clear_{pw}x{ph}"), |b| {
        b.iter(|| {
            painter.clear();
            black_box(&painter);
        });
    });

    // Large terminal
    let area_lg = Rect::new(0, 0, 200, 50);
    let mut painter_lg = Painter::for_area(area_lg, Mode::Braille);
    let (pw2, ph2) = painter_lg.size();

    c.bench_function(&format!("painter_clear_{pw2}x{ph2}"), |b| {
        b.iter(|| {
            painter_lg.clear();
            black_box(&painter_lg);
        });
    });
}

// Spectrum: fill painter with colored points (the inner loop)
fn bench_spectrum_draw(c: &mut Criterion) {
    let area = Rect::new(0, 0, 80, 10);
    let mut painter = Painter::for_area(area, Mode::Braille);
    let (canvas_w, canvas_h) = painter.size();
    let bands = 32;
    let spectrum: Vec<f64> = (0..bands)
        .map(|i| (i as f64 / bands as f64) * 0.8)
        .collect();
    let colors: Vec<ftui::PackedRgba> = (0..bands)
        .map(|i| {
            let frac = i as f64 / bands as f64;
            ftui::PackedRgba::rgb(
                (30.0 + 225.0 * frac) as u8,
                (215.0 - 115.0 * frac) as u8,
                (96.0 + 104.0 * frac) as u8,
            )
        })
        .collect();

    c.bench_function("spectrum_draw_32bands", |b| {
        b.iter(|| {
            painter.clear();
            let col_width = (usize::from(canvas_w) / bands).max(1);
            let col_w = col_width as i32;
            let canvas_w_i32 = canvas_w as i32;
            let baseline = canvas_h as i32 - 1;

            for (i, &val) in spectrum.iter().enumerate() {
                let height = (val * f64::from(canvas_h)).round() as i32;
                let x_start = (i * col_width) as i32;
                let color = colors[i];

                for dx in 0..col_w {
                    let x_pos = x_start + dx;
                    if x_pos >= canvas_w_i32 {
                        break;
                    }
                    for dy in 0..height {
                        painter.point_colored(x_pos, baseline - dy, color);
                    }
                }
            }
            black_box(&painter);
        });
    });
}

// Canvas render: translate painter buffer to terminal cells
fn bench_canvas_render(c: &mut Criterion) {
    let area = Rect::new(0, 0, 80, 10);
    let mut painter = Painter::for_area(area, Mode::Braille);
    let (canvas_w, canvas_h) = painter.size();

    // Fill with some data
    for x in 0..canvas_w as i32 {
        for y in 0..canvas_h as i32 / 2 {
            painter.point_colored(x, y, ftui::PackedRgba::rgb(30, 215, 96));
        }
    }

    let mut frame = make_frame(80, 24);

    c.bench_function("canvas_render_80x10", |b| {
        b.iter(|| {
            CanvasRef::from_painter(&painter).render(black_box(area), &mut frame);
            black_box(&frame);
        });
    });
}

// Line::from_spans forces into_owned() on every span
fn bench_line_from_spans(c: &mut Criterion) {
    c.bench_function("line_from_spans_3_borrowed", |b| {
        b.iter(|| {
            let line = Line::from_spans([
                Span::styled("Highway to Hell", ftui::Style::new()),
                Span::styled("AC/DC", ftui::Style::new()),
                Span::styled("Back in Black", ftui::Style::new()),
            ]);
            black_box(line)
        });
    });
}

// format! + to_string for time display (happens every frame)
fn bench_time_format(c: &mut Criterion) {
    c.bench_function("format_duration_pair", |b| {
        b.iter(|| {
            let elapsed = format_duration(black_box(std::time::Duration::from_secs(183)));
            let total = format_duration(black_box(std::time::Duration::from_secs(312)));
            let label = format!("{elapsed} / {total}");
            black_box(label)
        });
    });
}

fn format_duration(d: std::time::Duration) -> String {
    let secs = d.as_secs();
    let m = secs / 60;
    let s = secs % 60;
    format!("{m}:{s:02}")
}

// Full now-playing-like render (all the pieces together, no daemon)
fn bench_full_frame(c: &mut Criterion) {
    let mut frame = make_frame(120, 40);
    let area = Rect::new(0, 0, 120, 40);
    let mut painter = Painter::for_area(Rect::new(0, 0, 118, 10), Mode::Braille);
    let colors: Vec<ftui::PackedRgba> = (0..32)
        .map(|i| ftui::PackedRgba::rgb((30 + i * 7) as u8, (215 - i * 3) as u8, 96))
        .collect();
    let spectrum: Vec<f64> = (0..32).map(|i| (i as f64 / 32.0) * 0.7 + 0.1).collect();

    c.bench_function("full_now_playing_frame", |b| {
        b.iter(|| {
            // Block + border
            let outer = Block::new()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .title(" Now Playing ")
                .style(ftui::Style::new());
            let inner = outer.inner(area);
            outer.render(area, &mut frame);

            // Layout
            let chunks = Flex::vertical()
                .constraints([
                    Constraint::Fixed(3),
                    Constraint::Fixed(1),
                    Constraint::Fixed(1),
                    Constraint::Fixed(1),
                    Constraint::Fixed(1),
                    Constraint::Min(4),
                    Constraint::Fixed(1),
                ])
                .split(inner);

            // Track info (3 lines with spans)
            let track_rows = Flex::vertical()
                .constraints([
                    Constraint::Fixed(1),
                    Constraint::Fixed(1),
                    Constraint::Fixed(1),
                ])
                .split(chunks[0]);

            Paragraph::new(Line::from_spans([Span::styled(
                "Highway to Hell",
                ftui::Style::new(),
            )]))
            .render(track_rows[0], &mut frame);
            Paragraph::new(Line::from_spans([Span::styled(
                "AC/DC",
                ftui::Style::new(),
            )]))
            .render(track_rows[1], &mut frame);
            Paragraph::new(Line::from_spans([Span::styled(
                "Back in Black",
                ftui::Style::new(),
            )]))
            .render(track_rows[2], &mut frame);

            // Time label
            let label = format!("3:03 / 5:12");
            Paragraph::new(&*label).render(chunks[2], &mut frame);

            // Status line
            let line = Line::from_spans([
                Span::styled("▶", ftui::Style::new()),
                Span::raw("  "),
                Span::styled("vol 50", ftui::Style::new()),
            ]);
            Paragraph::new(line).render(chunks[3], &mut frame);

            // Spectrum
            let spec_area = chunks[5];
            let spec_block = Block::new()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded);
            let spec_inner = spec_block.inner(spec_area);
            spec_block.render(spec_area, &mut frame);

            painter.ensure_for_area(spec_inner, Mode::Braille);
            painter.clear();

            let (cw, ch) = painter.size();
            let col_width = (usize::from(cw) / 32).max(1);
            let col_w = col_width as i32;
            let cw_i32 = cw as i32;
            let baseline = ch as i32 - 1;

            for (i, &val) in spectrum.iter().enumerate() {
                let height = (val * f64::from(ch)).round() as i32;
                let x_start = (i * col_width) as i32;
                let color = colors[i];
                for dx in 0..col_w {
                    let x_pos = x_start + dx;
                    if x_pos >= cw_i32 {
                        break;
                    }
                    for dy in 0..height {
                        painter.point_colored(x_pos, baseline - dy, color);
                    }
                }
            }

            CanvasRef::from_painter(&painter).render(spec_inner, &mut frame);

            // Help line
            Paragraph::new("/ search  q quit").render(chunks[6], &mut frame);

            black_box(&frame);
        });
    });
}

criterion_group!(
    benches,
    bench_flex_layout,
    bench_painter_clear,
    bench_spectrum_draw,
    bench_canvas_render,
    bench_line_from_spans,
    bench_time_format,
    bench_full_frame,
);
criterion_main!(benches);
