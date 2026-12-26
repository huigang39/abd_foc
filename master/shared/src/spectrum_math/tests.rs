use super::*;
use std::{hint::black_box, time::Instant};

#[test]
#[ignore = "timing, run alone with --ignored --nocapture"]
fn benchmark_window_fft() {
    let data: Vec<_> = (0..65536).map(|i| (0.3 * i as f64).sin()).collect();
    for size in [1024, 4096, 16384] {
        let mut window = WindowFft::new(0..data.len(), size, |i| i as f64 * 0.0001).unwrap();
        let mut run = || {
            black_box(window.spectrum(|i| Some(data[i])).unwrap());
        };
        run();
        let mut samples = [0; 11];
        for time in &mut samples {
            let start = Instant::now();
            for _ in 0..5 {
                run();
            }
            *time = start.elapsed().as_nanos() / 5;
        }
        samples.sort_unstable();
        println!(
            "window_fft, 65536 samples, size {size}: {} us",
            samples[5] / 1000
        );
    }
}
