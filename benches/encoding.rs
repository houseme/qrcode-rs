//! Encoding benchmarks (criterion).
//!
//! Run with: `cargo bench --bench encoding`

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use qrcode_rs::bits::Bits;
use qrcode_rs::canvas::Canvas;
#[cfg(feature = "bench-internals")]
use qrcode_rs::canvas::MaskPattern;
use qrcode_rs::ec;
use qrcode_rs::optimize::{Parser, optimize_segments};
use qrcode_rs::parse::gs1::DigitalLink;
use qrcode_rs::structured_append::StructuredAppend;
use qrcode_rs::{EcLevel, Mode, QrCode, Version};
use std::hint::black_box;

fn prepared_canvas(version: Version, ec_level: EcLevel, payload: &[u8]) -> Canvas {
    let mut bits = Bits::new(version);
    bits.push_byte_data(payload).unwrap();
    bits.push_terminator(ec_level).unwrap();
    let data = bits.into_bytes();
    let (encoded_data, ec_data) = ec::construct_codewords(&data, version, ec_level).unwrap();

    let mut canvas = Canvas::new(version, ec_level);
    canvas.draw_all_functional_patterns();
    canvas.draw_data(&encoded_data, &ec_data);
    canvas
}

#[cfg(feature = "bench-internals")]
fn prepared_mask_candidates(version: Version, ec_level: EcLevel, payload: &[u8]) -> Vec<Canvas> {
    const ALL_PATTERNS_QR: [MaskPattern; 8] = [
        MaskPattern::Checkerboard,
        MaskPattern::HorizontalLines,
        MaskPattern::VerticalLines,
        MaskPattern::DiagonalLines,
        MaskPattern::LargeCheckerboard,
        MaskPattern::Fields,
        MaskPattern::Diamonds,
        MaskPattern::Meadow,
    ];

    ALL_PATTERNS_QR
        .iter()
        .map(|&pattern| {
            let mut canvas = prepared_canvas(version, ec_level, payload);
            canvas.apply_mask(pattern);
            canvas
        })
        .collect()
}

fn bench_encode(c: &mut Criterion) {
    let medium: Vec<u8> = (0..200).map(|i| (i % 256) as u8).collect();
    let long: Vec<u8> = (0..2000).map(|i| (i % 256) as u8).collect();

    let mut g = c.benchmark_group("encode");
    g.bench_function("short", |b| b.iter(|| QrCode::new(std::hint::black_box(b"hello")).unwrap()));
    g.bench_function("medium", |b| b.iter(|| QrCode::new(std::hint::black_box(&medium)).unwrap()));
    g.bench_function("long", |b| b.iter(|| QrCode::new(std::hint::black_box(&long)).unwrap()));

    // Fixed tiny payload at increasing versions to measure canvas/mask scaling.
    for v in [1_i16, 10, 20, 30, 40] {
        g.bench_function(format!("v{v}"), |b| {
            b.iter(|| QrCode::with_version(std::hint::black_box(b"hello"), Version::Normal(v), EcLevel::L).unwrap())
        });
    }

    // Batch encoding of 1000 short inputs.
    let batch_inputs: Vec<&[u8]> = (0..1000).map(|_| &b"hi"[..]).collect();
    g.bench_function("batch_1000", |b| {
        b.iter(|| QrCode::batch(std::hint::black_box(&batch_inputs), EcLevel::M).unwrap())
    });
    g.finish();

    let fixed_payload = b"https://example.com/fixed-version";
    let mut fixed = c.benchmark_group("fixed_version");
    fixed.bench_function("dynamic_v5", |b| {
        b.iter(|| QrCode::with_version(std::hint::black_box(fixed_payload), Version::Normal(5), EcLevel::M).unwrap())
    });
    fixed.bench_function("const_v5", |b| {
        b.iter(|| QrCode::with_const_version::<5, _>(std::hint::black_box(fixed_payload), EcLevel::M).unwrap())
    });
    fixed.finish();

    let mut mask = c.benchmark_group("mask_selection");
    for v in [1_i16, 10, 20, 30, 40] {
        let canvas = prepared_canvas(Version::Normal(v), EcLevel::L, b"mask");
        mask.bench_function(format!("v{v}_apply_best_mask"), |b| b.iter(|| canvas.apply_best_mask()));
    }
    for v in 1..=4 {
        let version = Version::Micro(v);
        let mut bits = Bits::new(version);
        bits.push_numeric_data(b"1").unwrap();
        bits.push_terminator(EcLevel::L).unwrap();
        let (encoded_data, ec_data) = ec::construct_codewords(&bits.into_bytes(), version, EcLevel::L).unwrap();
        let mut canvas = Canvas::new(version, EcLevel::L);
        canvas.draw_all_functional_patterns();
        canvas.draw_data(&encoded_data, &ec_data);
        mask.bench_function(format!("m{v}_apply_best_mask"), |b| b.iter(|| canvas.apply_best_mask()));
    }
    mask.finish();

    #[cfg(feature = "bench-internals")]
    {
        let mut mask_score = c.benchmark_group("mask_scoring");
        for v in [1_i16, 10, 20, 30, 40] {
            let candidates = prepared_mask_candidates(Version::Normal(v), EcLevel::L, b"mask");
            mask_score.bench_function(format!("v{v}_accelerated"), |b| {
                let mut scratch = Vec::new();
                b.iter(|| {
                    let mut best_score = u16::MAX;
                    for canvas in &candidates {
                        best_score = best_score.min(canvas.score_mask_for_bench(std::hint::black_box(&mut scratch)));
                    }
                    std::hint::black_box(best_score)
                })
            });

            mask_score.bench_function(format!("v{v}_scalar"), |b| {
                let mut scratch = Vec::new();
                b.iter(|| {
                    let mut best_score = u16::MAX;
                    for canvas in &candidates {
                        best_score =
                            best_score.min(canvas.score_mask_scalar_for_bench(std::hint::black_box(&mut scratch)));
                    }
                    std::hint::black_box(best_score)
                })
            });
        }
        mask_score.finish();
    }

    // Structured Append: split a payload across N symbols (per-symbol version
    // search via the tier-based path).
    let sa_payload: Vec<u8> = (0..400).map(|i| (i % 256) as u8).collect();
    let mut g = c.benchmark_group("structured_append");
    for &n in &[2_usize, 8, 16] {
        g.bench_function(format!("encode_{n}"), |b| {
            b.iter(|| {
                StructuredAppend::new(n as u8, std::hint::black_box(&sa_payload)).unwrap().encode(EcLevel::M).unwrap()
            })
        });
    }
    g.finish();
}

fn bench_forced_modes(c: &mut Criterion) {
    let mut group = c.benchmark_group("forced_mode");
    for (name, mode, data) in [
        ("numeric", Mode::Numeric, vec![b'1'; 7089]),
        ("alphanumeric", Mode::Alphanumeric, vec![b'A'; 4296]),
        ("byte", Mode::Byte, vec![0xff; 2953]),
        ("kanji", Mode::Kanji, b"\x93\x5f".repeat(1817)),
    ] {
        group.bench_function(name, |b| {
            b.iter(|| QrCode::builder(black_box(&data)).ec_level(EcLevel::L).force_mode(mode).build().unwrap())
        });
    }
    let oversized = vec![b'A'; 4297];
    let invalid = [vec![b'1'; 7088], vec![b'x']].concat();
    for (name, mode, data) in
        [("over_capacity", Mode::Alphanumeric, oversized), ("invalid_last_byte", Mode::Numeric, invalid)]
    {
        group.bench_function(name, |b| {
            b.iter(|| QrCode::builder(black_box(&data)).ec_level(EcLevel::L).force_mode(mode).build().err().unwrap())
        });
    }
    group.finish();
}

fn bench_mixed_batches(c: &mut Criterion) {
    let mut group = c.benchmark_group("mixed_batch");
    for count in [16, 256] {
        let inputs: Vec<_> = (0..count)
            .map(|i| match i % 4 {
                0 => format!("{i:024}").into_bytes(),
                1 => format!("ORDER-{i:06}").into_bytes(),
                2 => format!("https://example.org/item/{i}").into_bytes(),
                _ => vec![i as u8; 256],
            })
            .collect();
        group.throughput(Throughput::Elements(count as u64));
        group.bench_function(BenchmarkId::new("serial", count), |b| {
            b.iter(|| QrCode::batch(black_box(&inputs), EcLevel::M).unwrap())
        });
        #[cfg(feature = "parallel")]
        group.bench_function(BenchmarkId::new("parallel", count), |b| {
            b.iter(|| QrCode::par_batch(black_box(&inputs), EcLevel::M).unwrap())
        });
    }
    group.finish();
}

fn bench_micro_encoding(c: &mut Criterion) {
    let mut micro = c.benchmark_group("micro_encoding");
    for (name, payload) in [
        ("numeric", &b"12345"[..]),
        ("alphanumeric", &b"A"[..]),
        ("byte", &b"a"[..]),
        ("kanji", &b"\x93\x5f"[..]),
        ("mixed", &b"123a"[..]),
    ] {
        micro.bench_function(name, |b| {
            b.iter(|| qrcode_rs::bits::encode_auto_micro(std::hint::black_box(payload), EcLevel::L).unwrap())
        });
    }
    micro.finish();
}

fn bench_segmentation(c: &mut Criterion) {
    let numeric = vec![b'1'; 1024];
    let numeric_segments = Parser::new(&numeric).collect::<Vec<_>>();
    let alternating = [32, 256, 1024].map(|length| (length, b"A1".repeat(length / 2))).map(|(length, payload)| {
        let segments = Parser::new(&payload).collect::<Vec<_>>();
        (length, payload, segments)
    });
    let over_capacity = b"A1".repeat(3544);
    let worst_case_segments = Parser::new(&over_capacity).collect::<Vec<_>>();

    let mut segmentation = c.benchmark_group("segmentation");
    segmentation.bench_function("single_numeric_1024", |b| {
        b.iter(|| optimize_segments(std::hint::black_box(&numeric_segments), Version::Normal(10)))
    });
    for (length, _, segments) in &alternating {
        segmentation.bench_function(format!("alternating_{length}"), |b| {
            b.iter(|| optimize_segments(std::hint::black_box(segments), Version::Normal(10)))
        });
    }
    segmentation.bench_function("alternating_7088", |b| {
        b.iter(|| optimize_segments(std::hint::black_box(&worst_case_segments), Version::Normal(10)))
    });
    segmentation.finish();

    let mut automatic = c.benchmark_group("auto_encoding");
    let gs1 = b"A1".repeat(500);
    automatic.bench_function("gs1_mixed_1000", |b| b.iter(|| QrCode::for_gs1(black_box(&gs1)).unwrap()));
    automatic.bench_function("single_numeric_1024", |b| {
        b.iter(|| qrcode_rs::bits::encode_auto(std::hint::black_box(&numeric), EcLevel::L).unwrap())
    });
    for (length, payload, _) in &alternating {
        automatic.bench_function(format!("alternating_{length}"), |b| {
            b.iter(|| qrcode_rs::bits::encode_auto(std::hint::black_box(payload), EcLevel::L).unwrap())
        });
    }
    automatic.bench_function("alternating_7088_rejected", |b| {
        b.iter(|| {
            qrcode_rs::bits::encode_auto(std::hint::black_box(&over_capacity), EcLevel::L)
                .err()
                .expect("the alternating payload exceeds the largest normal QR capacity")
        })
    });
    automatic.finish();
}

fn bench_digital_link(c: &mut Criterion) {
    let mut group = c.benchmark_group("digital_link");
    for (name, uri) in [
        ("plain", "https://example.com/01/09520123456788/10/ABC1/21/12345?17=271231"),
        ("escaped", "https://example.com/01/09520123456788/10/A%2FB%25C/21/S%2BN%3D42?17=271231"),
    ] {
        let link = DigitalLink::parse(uri).unwrap();
        assert_eq!(link.to_string(), uri);
        group.bench_function(format!("parse/{name}"), |b| b.iter(|| DigitalLink::parse(black_box(uri)).unwrap()));
        group.bench_function(format!("format/{name}"), |b| b.iter(|| black_box(&link).to_string()));
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_encode,
    bench_micro_encoding,
    bench_segmentation,
    bench_forced_modes,
    bench_mixed_batches,
    bench_digital_link
);
criterion_main!(benches);
