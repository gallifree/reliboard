//! Measures the glide decoder on simulated traces.
//!
//! `cargo run --release -p keyboard-core --example glide_bench [words] [noise]`
//!
//! The simulated finger misses the keys, cuts corners and slows down when it
//! turns. It is no substitute for real traces, but it tells whether a change
//! to the decoder is an improvement.

use std::time::{Duration, Instant};

use keyboard_core::glide::GlideDecoder;
use keyboard_core::{Dictionary, Layout, LayoutKind, Page, Point};

fn main() {
    let mut args = std::env::args().skip(1);
    let count: usize = args.next().and_then(|a| a.parse().ok()).unwrap_or(5000);
    let noise: f32 = args.next().and_then(|a| a.parse().ok()).unwrap_or(1.0);

    let text = include_str!("../../../assets/fr.txt");
    let start = Instant::now();
    let dictionary = Dictionary::parse(text);
    println!("dictionary: {} words in {:?}", dictionary.len(), start.elapsed());

    // Words are drawn as often as they are used, among those that need a glide.
    let words: Vec<(&str, f64)> = text
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .map(|(word, zipf)| (word, 10f64.powf(zipf.parse::<f64>().unwrap() / 100.0)))
        .filter(|(word, _)| word.chars().count() > 2)
        .collect();
    let total: f64 = words.iter().map(|(_, weight)| weight).sum();

    for kind in [LayoutKind::Azerty, LayoutKind::Qwerty] {
        let layout = Layout::new(kind, Page::Letters, 400.0, 54.0);
        let start = Instant::now();
        let decoder = GlideDecoder::new(&dictionary, &layout);
        let setup = start.elapsed();
        let mut random = Random(0x9E37_79B9_7F4A_7C15);
        let (mut first, mut top3, mut time, mut slowest) = (0, 0, Duration::ZERO, Duration::ZERO);
        let mut missed = Vec::new();
        for _ in 0..count {
            let mut pick = random.uniform() as f64 * total;
            let word = words
                .iter()
                .find(|(_, weight)| {
                    pick -= weight;
                    pick <= 0.0
                })
                .map_or("bonjour", |(word, _)| word);
            let trace = simulate(word, &layout, noise, &mut random);
            let start = Instant::now();
            let found = decoder.decode(&dictionary, &trace, 3);
            let elapsed = start.elapsed();
            time += elapsed;
            slowest = slowest.max(elapsed);
            let texts: Vec<_> = found.iter().map(|c| &*dictionary.word(c.word).text).collect();
            first += usize::from(texts.first() == Some(&word));
            top3 += usize::from(texts.contains(&word));
            if texts.first() != Some(&word) {
                missed.push(format!("{word}→{}", texts.first().unwrap_or(&"∅")));
            }
        }
        let percent = |n: usize| 100.0 * n as f32 / count as f32;
        println!(
            "{kind:?}: first {:.1} %, top 3 {:.1} %, {:?} on average, {slowest:?} at worst, setup {setup:?}",
            percent(first),
            percent(top3),
            time / count as u32,
        );
        missed.dedup();
        println!("  e.g. {}", missed.iter().take(12).cloned().collect::<Vec<_>>().join(", "));
    }
}

fn simulate(word: &str, layout: &Layout, noise: f32, random: &mut Random) -> Vec<Point> {
    let unit = layout.unit;
    let mut targets: Vec<Point> =
        keyboard_core::dictionary::fold(word).iter().map(|&k| layout.letters[k as usize]).collect();
    targets.dedup();
    for target in &mut targets {
        target.x += 0.22 * noise * unit * random.normal();
        target.y += 0.25 * noise * unit * random.normal();
    }
    // One point every 8 ms, slowing down close to each key.
    let mut path = vec![targets[0]];
    for pair in targets.windows(2) {
        let distance = pair[0].distance(pair[1]) / unit;
        let steps = ((60.0 + 70.0 * (1.0 + distance).log2()) / 8.0).ceil() as usize;
        for step in 1..=steps {
            let t = step as f32 / steps as f32;
            path.push(pair[0].lerp(pair[1], t * t * (3.0 - 2.0 * t)));
        }
    }
    // A finger has inertia: averaging over time rounds the corners.
    let radius = 4isize;
    (0..path.len() as isize)
        .map(|i| {
            let reach = radius.min(i).min(path.len() as isize - 1 - i);
            let window = &path[(i - reach) as usize..=(i + reach) as usize];
            let n = window.len() as f32;
            let sum = window.iter().fold(Point::default(), |s, p| Point::new(s.x + p.x, s.y + p.y));
            let jitter = 0.015 * unit;
            Point::new(sum.x / n + jitter * random.normal(), sum.y / n + jitter * random.normal())
        })
        .collect()
}

/// xorshift64*: reproducible, and one dependency less.
struct Random(u64);

impl Random {
    fn uniform(&mut self) -> f32 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f32 / (1u64 << 24) as f32
    }

    fn normal(&mut self) -> f32 {
        let radius = (-2.0 * (1.0 - self.uniform()).ln()).sqrt();
        radius * (std::f32::consts::TAU * self.uniform()).cos()
    }
}
