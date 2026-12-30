//! Times the searches a keystroke triggers, on a real dictionary:
//! `cargo run --release -p fdict-core --example bench [FILE]`

use fdict_core::Dict;
use std::{hint::black_box, time::Instant};

fn main() {
    let path = std::env::args_os().nth(1).map_or_else(fdict_core::default_dict_path, Into::into);
    let start = Instant::now();
    let dict = Dict::open(&path).expect("cannot open the dictionary");
    println!("{:<30} {:>9.1} µs  ({} headwords)", "open", micros(start), dict.len());
    for (what, queries) in [
        ("one letter", &["s", "a", "c", "z"][..]),
        ("two letters", &["un", "co", "re", "qu"]),
        ("whole word", &["dictionary", "serendipity", "set", "naïve"]),
        ("typo (nothing starts with it)", &["dictionry", "serendipty", "xylophne", "ictionar"]),
    ] {
        let first = Instant::now();
        black_box(dict.search(queries[0], 18));
        let first = micros(first);
        let mut times: Vec<f64> = (0..100)
            .map(|i| {
                let t = Instant::now();
                black_box(dict.search(queries[i % queries.len()], 18));
                micros(t)
            })
            .collect();
        times.sort_by(f64::total_cmp);
        println!("{what:<30} {:>9.1} µs median {:>9.1} µs worst {first:>9.1} µs first", times[50], times[99]);
    }
}

fn micros(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1e6
}
