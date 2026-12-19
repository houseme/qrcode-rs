//! Concurrent correctness checks and an opt-in sustained workload.

use qrcode_rs::{EcLevel, QrCode, QrError};
use std::thread;
use std::time::{Duration, Instant};

fn exercise(workers: usize, rounds: usize) {
    let inputs = [
        b"1234567890".to_vec(),
        b"ORDER-2026/12".to_vec(),
        b"https://example.org/items/42".to_vec(),
        b"\x93\x5f".repeat(40),
        b"A1".repeat(128),
        (0..512).map(|i| (i * 73 + 19) as u8).collect(),
        vec![0xff; 1273], // Exact V40-H byte capacity.
    ];
    let levels = [EcLevel::L, EcLevel::M, EcLevel::Q, EcLevel::H];
    let expected = levels.map(|ec| QrCode::batch(&inputs, ec).unwrap());
    let micro = QrCode::new_micro(b"12345").unwrap();
    let oversized = vec![b'1'; 7090];
    let count = workers.checked_mul(rounds).expect("too many stress rounds");
    let mut latencies = vec![Duration::ZERO; count];
    let start = Instant::now();
    thread::scope(|scope| {
        let run = |worker: usize, samples: &mut [Duration]| {
            for (round, sample) in samples.iter_mut().enumerate() {
                let tier = (worker + round) % levels.len();
                let timer = Instant::now();
                let actual = QrCode::batch(&inputs, levels[tier]).unwrap();
                assert_eq!(actual.len(), inputs.len());
                for (index, (code, reference)) in actual.iter().zip(&expected[tier]).enumerate() {
                    assert_eq!(code.info(), reference.info(), "worker {worker}, round {round}, input {index}");
                    assert_eq!(code.colors(), reference.colors(), "worker {worker}, round {round}, input {index}");
                }
                let mut stream = QrCode::stream([&oversized, &inputs[0]]);
                assert_eq!(stream.next().unwrap().err(), Some(QrError::DataTooLong));
                assert_eq!(stream.next().unwrap().unwrap().colors(), expected[1][0].colors());
                assert_eq!(QrCode::new_micro(b"12345").unwrap().colors(), micro.colors());

                let index = round % inputs.len();
                let code = &actual[index];
                let reference = &expected[tier][index];
                assert_eq!(code.render::<char>().try_build().unwrap(), reference.render::<char>().build());
                #[cfg(feature = "image")]
                {
                    use image::Luma;
                    let image = code.render::<Luma<u8>>().module_dimensions(3, 5).try_build().unwrap();
                    let side = code.width() as u32 + 8;
                    assert_eq!(image.dimensions(), (side * 3, side * 5));
                    for (i, color) in reference.colors().iter().enumerate() {
                        let x = (i % code.width()) as u32 + 4;
                        let y = (i / code.width()) as u32 + 4;
                        assert_eq!(image[(x * 3 + 2, y * 5 + 4)], Luma([color.select(0, 255)]));
                    }
                }
                *sample = timer.elapsed();
            }
        };
        for (worker, samples) in latencies.chunks_exact_mut(rounds).enumerate() {
            scope.spawn(move || run(worker, samples));
        }
    });
    let elapsed = start.elapsed();
    latencies.sort_unstable();
    let percentile = |p: usize| -> Duration { latencies[(latencies.len() * p).div_ceil(100) - 1] };
    let symbols = latencies.len() * (inputs.len() + 2);
    eprintln!(
        "workers={workers}, rounds per worker={rounds}, {symbols} symbols in {elapsed:.3?}, {:.0} symbols/s, round p50 {:?}, p95 {:?}, p99 {:?}",
        symbols as f64 / elapsed.as_secs_f64(),
        percentile(50),
        percentile(95),
        percentile(99)
    );
}

#[test]
fn concurrent_batches_match_serial_output_and_recover_after_errors() {
    exercise(2, 4);
}

#[test]
#[ignore = "sustained workload, run with cargo test --release --test stress -- --ignored --nocapture"]
fn sustained_mixed_load() {
    let setting = |name, default| match std::env::var(name) {
        Ok(value) => value.parse::<std::num::NonZeroUsize>().expect("expected a positive integer").get(),
        Err(std::env::VarError::NotPresent) => default,
        Err(error) => panic!("{name} is invalid: {error}"),
    };
    exercise(setting("QR_STRESS_THREADS", 4), setting("QR_STRESS_ROUNDS", 250));
}
