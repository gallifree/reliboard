//! Glide typing: from a finger trace to words.
//!
//! Each word has an ideal path, the line joining its keys. Decoding goes from
//! cheap to precise:
//!
//! 1. keep the paths that start and end near the trace and are about as long;
//! 2. compare both curves point by point, after resampling them evenly;
//! 3. for the best ones, check that the finger went by every letter in order.
//!
//! The scores are negative log-likelihoods, so that the distances and the word
//! frequency can simply be added up. Distances are in key widths.

use crate::dictionary::{Dictionary, NONE, WordId};
use crate::geometry::{Point, path_length, resample};
use crate::layout::Layout;

const SAMPLES: usize = 48;
/// How far the first and last keys may be from the ends of the trace.
const END_RADIUS: f32 = 1.6;
/// How many paths go through the precise comparison.
const SHORTLIST: usize = 160;

/// Weight of the average squared distance between both curves.
const CURVE_WEIGHT: f32 = 14.0;
/// Weight of the squared distance between each key and the trace.
const LETTER_WEIGHT: f32 = 2.2;
/// Weight of the log-frequency against the geometry.
const FREQUENCY_WEIGHT: f32 = 1.5;

#[derive(Clone, Copy, Debug)]
pub struct Candidate {
    pub word: WordId,
    /// Lower is better.
    pub cost: f32,
}

pub struct GlideDecoder {
    /// Key centers, in key widths.
    letters: [Point; 26],
    unit: f32,
    /// Length of each path of the dictionary, in key widths.
    lengths: Vec<f32>,
    /// Paths by first and last letter.
    buckets: Vec<Vec<u32>>,
}

impl GlideDecoder {
    /// `layout` must be a page of letters.
    pub fn new(dictionary: &Dictionary, layout: &Layout) -> Self {
        let unit = layout.unit;
        let mut decoder = Self {
            letters: layout.letters.map(|p| Point::new(p.x / unit, p.y / unit)),
            unit,
            lengths: Vec::with_capacity(dictionary.paths.len()),
            buckets: vec![Vec::new(); 26 * 26],
        };
        decoder.sync(dictionary);
        decoder
    }

    /// Takes in the words learned since the last call.
    pub fn sync(&mut self, dictionary: &Dictionary) {
        for path in self.lengths.len() as u32..dictionary.paths.len() as u32 {
            let keys = dictionary.path_letters(path);
            let key = |i: usize| self.letters[keys[i] as usize];
            self.lengths.push((1..keys.len()).map(|i| key(i - 1).distance(key(i))).sum());
            // A single key is a tap, not a glide.
            if let [first, .., last] = *keys {
                self.buckets[first as usize * 26 + last as usize].push(path);
            }
        }
    }

    /// The `count` most likely words for a trace in layout coordinates.
    pub fn decode(&self, dictionary: &Dictionary, trace: &[Point], count: usize) -> Vec<Candidate> {
        if trace.len() < 2 {
            return Vec::new();
        }
        let trace: Vec<_> =
            trace.iter().map(|p| Point::new(p.x / self.unit, p.y / self.unit)).collect();
        let mut curve = [Point::default(); SAMPLES];
        resample(&trace, &mut curve);

        let mut shortlist = self.shortlist(dictionary, &curve, path_length(&trace));
        if shortlist.len() > SHORTLIST {
            shortlist.select_nth_unstable_by(SHORTLIST, |a, b| a.1.total_cmp(&b.1));
            shortlist.truncate(SHORTLIST);
        }

        let mut candidates = Vec::new();
        for (path, curve_cost) in shortlist {
            let letters = self.letter_cost(dictionary.path_letters(path), &curve);
            let mut word = dictionary.paths[path as usize].words;
            while word != NONE {
                let entry = dictionary.word(word);
                let cost = curve_cost + LETTER_WEIGHT * letters - frequency_bonus(entry.zipf());
                candidates.push(Candidate { word, cost });
                word = entry.next_in_path;
            }
        }
        candidates.sort_unstable_by(|a, b| a.cost.total_cmp(&b.cost));
        candidates.truncate(count);
        candidates
    }

    /// Paths with plausible ends and length, with the cost of their curve.
    fn shortlist(
        &self,
        dictionary: &Dictionary,
        curve: &[Point; SAMPLES],
        length: f32,
    ) -> Vec<(u32, f32)> {
        let near = |p: Point| {
            (0..26).filter(move |&k| self.letters[k].distance_sq(p) < END_RADIUS * END_RADIUS)
        };
        let slack = 1.5 + 0.3 * length;
        let mut keys = Vec::with_capacity(32);
        let mut ideal = [Point::default(); SAMPLES];
        let mut found = Vec::new();
        for first in near(curve[0]) {
            for last in near(curve[SAMPLES - 1]) {
                for &path in &self.buckets[first * 26 + last] {
                    if (self.lengths[path as usize] - length).abs() > slack {
                        continue;
                    }
                    keys.clear();
                    let letters = dictionary.path_letters(path);
                    keys.extend(letters.iter().map(|&k| self.letters[k as usize]));
                    resample(&keys, &mut ideal);
                    let sum: f32 = curve.iter().zip(&ideal).map(|(a, b)| a.distance_sq(*b)).sum();
                    found.push((path, CURVE_WEIGHT * sum / SAMPLES as f32));
                }
            }
        }
        found
    }

    /// Sum over the letters of the squared distance to the trace, each letter
    /// being matched to a point of the trace that comes after the previous one.
    fn letter_cost(&self, letters: &[u8], curve: &[Point; SAMPLES]) -> f32 {
        // best[i]: cost of the letters so far, the last one being at or before i.
        let mut best = [f32::INFINITY; SAMPLES];
        best.fill(self.letters[letters[0] as usize].distance_sq(curve[0]));
        for &letter in &letters[1..] {
            let key = self.letters[letter as usize];
            let mut minimum = f32::INFINITY;
            for (cost, point) in best.iter_mut().zip(curve) {
                minimum = minimum.min(*cost + key.distance_sq(*point));
                *cost = minimum;
            }
        }
        // The last letter is where the finger was lifted.
        let last = self.letters[letters[letters.len() - 1] as usize];
        best[SAMPLES - 1] + 0.5 * last.distance_sq(curve[SAMPLES - 1])
    }
}

fn frequency_bonus(zipf: f32) -> f32 {
    FREQUENCY_WEIGHT * zipf
}
