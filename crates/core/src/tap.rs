//! Tap typing: completes and corrects the word being typed.
//!
//! An edit distance is computed against the whole dictionary at once by
//! walking its trie. Hitting the wrong key costs what the distance between the
//! finger and the key makes it cost, so a near miss is cheap and a letter from
//! the other side of the keyboard is not.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashSet};

use crate::dictionary::{Dictionary, NONE, WordId};
use crate::geometry::Point;

/// One tapped letter.
#[derive(Clone, Copy, Debug)]
pub struct Tap {
    pub letter: u8,
    /// Where the finger landed, in key widths. Unknown for letters that were
    /// picked from a popup or brought back by an undo: those are trusted.
    pub point: Option<Point>,
}

#[derive(Clone, Copy, Debug)]
pub struct Match {
    pub word: WordId,
    /// Cost of the differences between the taps and the word, 0 if none.
    pub distance: f32,
    /// Lower is better: takes the frequency into account.
    pub cost: f32,
    /// Whether the word goes on after what was typed.
    pub completion: bool,
}

const WRONG_KEY: f32 = 2.5;
const WRONG_KEY_MAX: f32 = 7.0;
const EXTRA_LETTER: f32 = 4.5;
const MISSING_LETTER: f32 = 4.5;
/// A letter that should have been doubled, or the other way around.
const DOUBLED_LETTER: f32 = 2.0;
const SWAPPED_LETTERS: f32 = 3.5;
const FREQUENCY_WEIGHT: f32 = 1.5;
const COMPLETION: f32 = 1.0;
const COMPLETION_PER_LETTER: f32 = 0.35;

/// Finds the `count` best words for `taps`. `letters` are the key centers, in
/// key widths.
pub fn search(
    dictionary: &Dictionary,
    letters: &[Point; 26],
    taps: &[Tap],
    count: usize,
) -> Vec<Match> {
    if taps.is_empty() {
        return Vec::new();
    }
    let max_distance = match taps.len() {
        1 => 0.0,
        2..=3 => 4.6,
        4..=6 => 7.5,
        _ => 9.5,
    };
    let mut walk = Walk { dictionary, letters, taps, max_distance, reached: Vec::new() };
    let first_row: Vec<f32> = (0..=taps.len()).map(|i| i as f32 * EXTRA_LETTER).collect();
    walk.visit_children(0, None, &first_row, None);
    best_words(dictionary, walk.reached, count)
}

struct Walk<'a> {
    dictionary: &'a Dictionary,
    letters: &'a [Point; 26],
    taps: &'a [Tap],
    max_distance: f32,
    /// Nodes whose prefix matches everything typed so far.
    reached: Vec<(u32, f32)>,
}

impl Walk<'_> {
    fn visit_children(
        &mut self,
        node: u32,
        letter: Option<u8>,
        row: &[f32],
        before: Option<&[f32]>,
    ) {
        let mut child = self.dictionary.nodes[node as usize].child;
        let mut next = vec![0.0; row.len()];
        while child != NONE {
            let current = self.dictionary.nodes[child as usize];
            self.fill_row(&mut next, current.letter, letter, row, before);
            if next[self.taps.len()] <= self.max_distance {
                self.reached.push((child, next[self.taps.len()]));
            }
            if next.iter().any(|&cost| cost <= self.max_distance) {
                self.visit_children(child, Some(current.letter), &next, Some(row));
            }
            child = current.sibling;
        }
    }

    /// One row of a Damerau-Levenshtein table: `next[i]` is the cost of
    /// turning the first `i` taps into the letters down to this node.
    fn fill_row(
        &self,
        next: &mut [f32],
        letter: u8,
        previous: Option<u8>,
        row: &[f32],
        before: Option<&[f32]>,
    ) {
        let missing = if previous == Some(letter) { DOUBLED_LETTER } else { MISSING_LETTER };
        next[0] = row[0] + missing;
        for (i, tap) in self.taps.iter().enumerate() {
            let repeated = i > 0 && self.taps[i - 1].letter == tap.letter;
            let extra = if repeated { DOUBLED_LETTER } else { EXTRA_LETTER };
            let mut cost = (row[i] + self.key_cost(tap, letter))
                .min(row[i + 1] + missing)
                .min(next[i] + extra);
            if let (Some(before), Some(previous)) = (before, previous)
                && i > 0
                && tap.letter == previous
                && self.taps[i - 1].letter == letter
                && previous != letter
            {
                cost = cost.min(before[i - 1] + SWAPPED_LETTERS);
            }
            next[i + 1] = cost;
        }
    }

    fn key_cost(&self, tap: &Tap, letter: u8) -> f32 {
        if tap.letter == letter {
            return 0.0;
        }
        let Some(point) = tap.point else { return WRONG_KEY_MAX };
        let squared = |key: u8| self.letters[key as usize].distance_sq(point);
        // Relative to the key that was hit: the border between two keys is free
        // to go either way.
        (0.4 + WRONG_KEY * (squared(letter) - squared(tap.letter))).clamp(0.4, WRONG_KEY_MAX)
    }
}

/// Entry of the best-first search: a word, or a subtree and its best hope.
struct Step {
    cost: f32,
    distance: f32,
    extra_letters: u32,
    target: Target,
}

enum Target {
    Node(u32),
    Word(WordId),
}

impl Ord for Step {
    fn cmp(&self, other: &Self) -> Ordering {
        // BinaryHeap pops the greatest first, and we want the lowest cost.
        other.cost.total_cmp(&self.cost)
    }
}

impl PartialOrd for Step {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Step {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for Step {}

fn best_words(dictionary: &Dictionary, reached: Vec<(u32, f32)>, count: usize) -> Vec<Match> {
    let penalty = |letters: u32| match letters {
        0 => 0.0,
        n => COMPLETION + COMPLETION_PER_LETTER * n as f32,
    };
    let mut heap: BinaryHeap<_> = reached
        .into_iter()
        .map(|(node, distance)| Step {
            cost: distance - FREQUENCY_WEIGHT * dictionary.nodes[node as usize].best,
            distance,
            extra_letters: 0,
            target: Target::Node(node),
        })
        .collect();
    let mut matches = Vec::with_capacity(count);
    let mut seen = HashSet::new();
    while let Some(Step { cost, distance, extra_letters, target }) = heap.pop() {
        let node = match target {
            Target::Node(node) => dictionary.nodes[node as usize],
            Target::Word(word) => {
                if seen.insert(word) {
                    matches.push(Match { word, distance, cost, completion: extra_letters > 0 });
                    if matches.len() == count {
                        break;
                    }
                }
                continue;
            }
        };
        let mut word = node.words;
        while word != NONE {
            let entry = dictionary.word(word);
            let cost = distance + penalty(extra_letters) - FREQUENCY_WEIGHT * entry.zipf();
            heap.push(Step { cost, distance, extra_letters, target: Target::Word(word) });
            word = entry.next;
        }
        let extra_letters = extra_letters + 1;
        let mut child = node.child;
        while child != NONE {
            let next = &dictionary.nodes[child as usize];
            let cost = distance + penalty(extra_letters) - FREQUENCY_WEIGHT * next.best;
            heap.push(Step { cost, distance, extra_letters, target: Target::Node(child) });
            child = next.sibling;
        }
    }
    matches
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dictionary::fold;
    use crate::layout::{Layout, LayoutKind, Page};

    const WORDS: &str = "bonjour\t512\nbonsoir\t470\nbon\t590\nbonne\t570\nété\t622\nêtre\t630\n\
                         c'est\t660\nce\t678\nclavier\t411\nappeler\t480\nje\t690\n";

    fn letters() -> [Point; 26] {
        Layout::new(LayoutKind::Azerty, Page::Letters, 10.0, 1.3).letters
    }

    fn best(typed: &str, count: usize) -> Vec<(String, bool)> {
        let dictionary = Dictionary::parse(WORDS);
        let letters = letters();
        let taps: Vec<_> = fold(typed)
            .into_iter()
            .map(|letter| Tap { letter, point: Some(letters[letter as usize]) })
            .collect();
        search(&dictionary, &letters, &taps, count)
            .iter()
            .map(|m| (dictionary.word(m.word).text.to_string(), m.completion))
            .collect()
    }

    #[test]
    fn accents_and_apostrophes_come_back() {
        assert_eq!(best("ete", 1)[0].0, "été");
        assert_eq!(best("cest", 1)[0].0, "c'est");
    }

    #[test]
    fn typos_are_corrected() {
        assert_eq!(best("bonjoir", 1)[0].0, "bonjour"); // neighbouring key
        assert_eq!(best("bonjuor", 1)[0].0, "bonjour"); // swapped
        assert_eq!(best("bnjour", 1)[0].0, "bonjour"); // missing
        assert_eq!(best("clavvier", 1)[0].0, "clavier"); // doubled
        assert_eq!(best("apeler", 1)[0].0, "appeler"); // not doubled
    }

    #[test]
    fn unfinished_words_are_completed() {
        let found = best("bonj", 1);
        assert_eq!(found[0], ("bonjour".to_owned(), true));
        assert_eq!(best("bon", 1)[0], ("bon".to_owned(), false));
    }

    #[test]
    fn a_word_is_only_offered_once() {
        let found = best("bon", 10);
        let unique: HashSet<_> = found.iter().map(|(word, _)| word).collect();
        assert_eq!(unique.len(), found.len());
    }

    #[test]
    fn a_letter_picked_from_a_popup_is_not_second_guessed() {
        let dictionary = Dictionary::parse("ce\t678\nve\t100\n");
        let tap = |c: char| Tap { letter: fold(&c.to_string())[0], point: None };
        let found = search(&dictionary, &letters(), &[tap('v'), tap('e')], 3);
        assert_eq!(&*dictionary.word(found[0].word).text, "ve");
        assert_eq!(found.len(), 1);
    }
}
