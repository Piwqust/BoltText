//! How long it takes to open files: `cargo run --release -p bolttext-core --example open -- <files>`. Each is opened five
//! times, and the quickest counts: that one had the processors for itself.

use std::{path::Path, time::Instant};

use bolttext_core::file::{Opened, open};

fn main() {
    for file in std::env::args().skip(1) {
        let mut took = Vec::new();
        let mut what = String::new();
        for _ in 0..5 {
            let start = Instant::now();
            let opened = open(Path::new(&file), None, Some("ru")).expect(&file);
            took.push(start.elapsed().as_secs_f64() * 1000.0);
            what = match opened {
                Opened::Text(text) => {
                    format!("{} MB, {}, {}", text.stamp.len >> 20, text.charset.name(), text.ending.name())
                }
                Opened::Bytes { .. } => "no text".into(),
            };
        }
        took.sort_by(f64::total_cmp);
        println!("{:8.1} ms  (middle {:.1})  {what}  {file}", took[0], took[2]);
    }
}
