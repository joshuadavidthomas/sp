use criterion::Criterion;
use criterion::black_box;
use criterion::criterion_group;
use criterion::criterion_main;
use sp_spectrum::SpectrumAnalyzer;

fn bench_analyze_2048(c: &mut Criterion) {
    let mut analyzer = SpectrumAnalyzer::new(2048, 32, 44100);

    // Generate a test signal: 440 Hz sine wave
    let samples: Vec<f64> = (0..2048)
        .map(|i| {
            let t = i as f64 / 44100.0;
            (2.0 * std::f64::consts::PI * 440.0 * t).sin()
        })
        .collect();

    c.bench_function("analyze_2048_samples_32_bands", |b| {
        b.iter(|| analyzer.analyze(black_box(&samples)));
    });
}

fn bench_analyze_4096(c: &mut Criterion) {
    let mut analyzer = SpectrumAnalyzer::new(4096, 32, 44100);

    let samples: Vec<f64> = (0..4096)
        .map(|i| {
            let t = i as f64 / 44100.0;
            (2.0 * std::f64::consts::PI * 440.0 * t).sin()
        })
        .collect();

    c.bench_function("analyze_4096_samples_32_bands", |b| {
        b.iter(|| analyzer.analyze(black_box(&samples)));
    });
}

fn bench_analyze_64_bands(c: &mut Criterion) {
    let mut analyzer = SpectrumAnalyzer::new(2048, 64, 44100);

    let samples: Vec<f64> = (0..2048)
        .map(|i| {
            let t = i as f64 / 44100.0;
            (2.0 * std::f64::consts::PI * 440.0 * t).sin()
        })
        .collect();

    c.bench_function("analyze_2048_samples_64_bands", |b| {
        b.iter(|| analyzer.analyze(black_box(&samples)));
    });
}

criterion_group!(
    benches,
    bench_analyze_2048,
    bench_analyze_4096,
    bench_analyze_64_bands
);
criterion_main!(benches);
