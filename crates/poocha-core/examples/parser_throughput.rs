use std::path::PathBuf;
use std::time::{Duration, Instant};

use poocha_core::terminal::Terminal;

fn main() {
    let bigfile = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../benchmarks/bigfile.txt");
    let plain = std::fs::read(bigfile).expect("benchmarks/bigfile.txt is required");
    let sequences = sequence_input(8 * 1024 * 1024);

    measure("plain-text benchmark", &plain);
    measure("sequence-heavy benchmark", &sequences);
}

fn sequence_input(size: usize) -> Vec<u8> {
    let block = b"abc\x1b[1;31mDEF\x1b[0m\r\n\x1b]8;;https://example.com\x07link\x1b]8;;\x07\n";
    let mut result = Vec::with_capacity(size);
    while result.len() < size {
        result.extend_from_slice(block);
    }
    result.truncate(size);
    result
}

fn measure(name: &str, input: &[u8]) {
    let mut samples = Vec::new();
    for _ in 0..5 {
        let start = Instant::now();
        let mut terminal = Terminal::new(80, 200, 1_000);
        for chunk in input.chunks(64 * 1024) {
            let events = terminal.feed(chunk, 0);
            std::hint::black_box(events);
        }
        samples.push(start.elapsed());
    }
    samples.sort();
    let median = samples[samples.len() / 2];
    let megabytes = input.len() as f64 / (1024.0 * 1024.0);
    println!(
        "{name}: input_mib={megabytes:.2} median_ms={} mib_per_s={:.2}",
        median.as_millis(),
        megabytes / seconds(median)
    );
}

fn seconds(duration: Duration) -> f64 {
    duration.as_secs_f64().max(f64::EPSILON)
}
