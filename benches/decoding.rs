//! Scan prepared grayscale frames. Encoding and rendering are outside timing.

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use image::{GrayImage, Luma};
#[cfg(feature = "decode-rqrr")]
use qrcode_rs::decode::rqrr::RqrrDecoder;
use qrcode_rs::decode::rxing::RxingDecoder;
use qrcode_rs::decode::{GrayPixels, QrDecoder};
use qrcode_rs::{EcLevel, QrCode, Version};
use std::hint::black_box;

fn bench_decode(c: &mut Criterion) {
    let mut group = c.benchmark_group("decode");
    let decoder = RxingDecoder::new();
    for (name, version, data) in [
        ("micro_m1", Version::Micro(1), b"12345".to_vec()),
        ("normal_v1", Version::Normal(1), b"hello".to_vec()),
        ("normal_v10", Version::Normal(10), vec![b'x'; 200]),
        ("normal_v40", Version::Normal(40), vec![b'y'; 2000]),
    ] {
        let code = QrCode::with_version(&data, version, EcLevel::L).unwrap();
        let image = code.render::<Luma<u8>>().module_dimensions(6, 6).build();
        let pixels = GrayPixels::from(&image);
        // Refuse to time a missed detection as a fast successful decode.
        let decoded = decoder.decode(pixels).unwrap();
        assert_eq!(decoded.len(), 1, "{name}");
        assert_eq!(decoded[0].data(), data, "{name}");
        group.throughput(Throughput::Elements(image.as_raw().len() as u64));
        group
            .bench_function(BenchmarkId::new("rxing", name), |b| b.iter(|| decoder.decode(black_box(pixels)).unwrap()));
        #[cfg(feature = "decode-rqrr")]
        if !version.is_micro() {
            let rqrr = RqrrDecoder::new();
            let decoded = rqrr.decode(pixels).unwrap();
            assert_eq!(decoded.len(), 1, "{name}");
            assert_eq!(decoded[0].data(), data, "{name}");
            group
                .bench_function(BenchmarkId::new("rqrr", name), |b| b.iter(|| rqrr.decode(black_box(pixels)).unwrap()));
        }
    }
    let blank = GrayImage::from_pixel(1280, 720, Luma([255]));
    let pixels = GrayPixels::from(&blank);
    assert!(decoder.scan(pixels).unwrap().is_empty());
    group.throughput(Throughput::Elements(blank.as_raw().len() as u64));
    group.bench_function("rxing/blank_720p", |b| b.iter(|| decoder.scan(black_box(pixels)).unwrap()));
    group.finish();
}

criterion_group!(benches, bench_decode);
criterion_main!(benches);
