//! Words, their frequencies, and what was learned from the user.
//!
//! Words are looked up by the keys that type them: `été`, `Été` and `ete` are
//! all `e t e`, and `c'est` is `c e s t`. Accents and apostrophes therefore
//! come back by themselves, both when tapping and when gliding.

use std::collections::HashMap;

pub type WordId = u32;
pub(crate) const NONE: u32 = u32::MAX;

/// Frequency given to words that are only known from the user.
const LEARNED_ZIPF: f32 = 3.5;
/// An unknown word is learned the second time it is written: once is a typo.
const USES_BEFORE_LEARNING: u32 = 2;

#[derive(Clone, Debug)]
pub struct Word {
    pub text: Box<str>,
    /// Base-10 logarithm of the occurrences per billion words.
    zipf: f32,
    uses: u32,
    /// Next word typed with the same keys.
    pub(crate) next: WordId,
    /// Next word glided with the same path (double letters count once).
    pub(crate) next_in_path: WordId,
}

impl Word {
    /// Frequency, including the user's own habits.
    pub fn zipf(&self) -> f32 {
        self.zipf + 0.6 * (1.0 + self.uses as f32).log10()
    }
}

/// Trie node, children being linked through `sibling`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Node {
    pub letter: u8,
    pub child: u32,
    pub sibling: u32,
    pub words: WordId,
    /// Highest frequency in the subtree, to explore the likely words first.
    pub best: f32,
}

/// All the words that share one glide path.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Path {
    start: u32,
    len: u8,
    pub words: WordId,
}

pub struct Dictionary {
    words: Vec<Word>,
    by_text: HashMap<Box<str>, WordId>,
    pub(crate) nodes: Vec<Node>,
    path_letters: Vec<u8>,
    pub(crate) paths: Vec<Path>,
    path_index: HashMap<Box<[u8]>, u32>,
    /// Words the user wrote that are not in the dictionary yet.
    unknown: HashMap<String, u32>,
    dirty: bool,
}

impl Dictionary {
    pub fn new() -> Self {
        let root = Node { letter: 0, child: NONE, sibling: NONE, words: NONE, best: 0.0 };
        Self {
            words: Vec::new(),
            by_text: HashMap::new(),
            nodes: vec![root],
            path_letters: Vec::new(),
            paths: Vec::new(),
            path_index: HashMap::new(),
            unknown: HashMap::new(),
            dirty: false,
        }
    }

    /// Reads `word<TAB>zipf*100` lines, as written by `build_dictionary.py`.
    pub fn parse(text: &str) -> Self {
        let mut dictionary = Self::new();
        for (word, zipf) in text.lines().filter_map(|line| line.split_once('\t')) {
            if let Ok(zipf) = zipf.trim().parse::<f32>() {
                dictionary.insert(word, zipf / 100.0, 0);
            }
        }
        dictionary
    }

    pub fn len(&self) -> usize {
        self.words.len()
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    pub fn word(&self, id: WordId) -> &Word {
        &self.words[id as usize]
    }

    /// Finds a word as written, or as it would be at the start of a sentence.
    pub fn find(&self, text: &str) -> Option<WordId> {
        let lookup = |text: &str| self.by_text.get(text).copied();
        lookup(text).or_else(|| lookup(&text.to_lowercase()))
    }

    pub(crate) fn path_letters(&self, path: u32) -> &[u8] {
        let path = &self.paths[path as usize];
        &self.path_letters[path.start as usize..][..path.len as usize]
    }

    fn insert(&mut self, text: &str, zipf: f32, uses: u32) {
        let keys = fold(text);
        if keys.is_empty() || keys.len() > 40 || self.by_text.contains_key(text) {
            return;
        }
        let id = self.words.len() as WordId;
        let mut word = Word { text: text.into(), zipf, uses, next: NONE, next_in_path: NONE };
        let frequency = word.zipf();

        let mut node = 0;
        for &letter in &keys {
            node = self.child_or_insert(node, letter);
            self.nodes[node].best = self.nodes[node].best.max(frequency);
        }
        word.next = std::mem::replace(&mut self.nodes[node].words, id);

        let mut path_keys = keys;
        path_keys.dedup();
        let path =
            *self.path_index.entry(path_keys.into_boxed_slice()).or_insert_with_key(|keys| {
                let start = self.path_letters.len() as u32;
                self.path_letters.extend_from_slice(keys);
                self.paths.push(Path { start, len: keys.len() as u8, words: NONE });
                self.paths.len() as u32 - 1
            });
        word.next_in_path = std::mem::replace(&mut self.paths[path as usize].words, id);

        self.by_text.insert(text.into(), id);
        self.words.push(word);
    }

    fn child_or_insert(&mut self, parent: usize, letter: u8) -> usize {
        let mut child = self.nodes[parent].child;
        while child != NONE {
            if self.nodes[child as usize].letter == letter {
                return child as usize;
            }
            child = self.nodes[child as usize].sibling;
        }
        let new = self.nodes.len() as u32;
        let sibling = std::mem::replace(&mut self.nodes[parent].child, new);
        self.nodes.push(Node { letter, child: NONE, sibling, words: NONE, best: 0.0 });
        new as usize
    }

    /// Takes note that the user wrote `text`.
    pub fn learn(&mut self, text: &str) {
        self.record(text, 1);
    }

    fn record(&mut self, text: &str, uses: u32) {
        if let Some(id) = self.find(text) {
            let word = &mut self.words[id as usize];
            word.uses = word.uses.saturating_add(uses);
            let frequency = word.zipf();
            let mut node = 0;
            for letter in fold(&self.words[id as usize].text) {
                node = self.child_or_insert(node, letter);
                self.nodes[node].best = self.nodes[node].best.max(frequency);
            }
        } else {
            let letters = fold(text).len();
            if !(2..=40).contains(&letters) || text.contains(char::is_numeric) {
                return;
            }
            let count = self.unknown.entry(text.to_owned()).or_default();
            *count = count.saturating_add(uses);
            if *count >= USES_BEFORE_LEARNING {
                let count = *count;
                self.unknown.remove(text);
                self.insert(text, LEARNED_ZIPF, count);
            }
        }
        self.dirty = true;
    }

    /// What was learned, to be given back to [`Self::load_learned`]. Returns
    /// `None` when nothing changed since the last call.
    pub fn take_learned(&mut self) -> Option<String> {
        if !std::mem::take(&mut self.dirty) {
            return None;
        }
        let known = self.words.iter().filter(|w| w.uses > 0).map(|w| (&*w.text, w.uses));
        let unknown = self.unknown.iter().map(|(text, uses)| (text.as_str(), *uses));
        let mut lines: Vec<_> = known.chain(unknown).collect();
        lines.sort_unstable();
        Some(lines.iter().map(|(text, uses)| format!("{text}\t{uses}\n")).collect())
    }

    pub fn load_learned(&mut self, text: &str) {
        for (word, uses) in text.lines().filter_map(|line| line.split_once('\t')) {
            if let Ok(uses) = uses.trim().parse() {
                self.record(word, uses);
            }
        }
        self.dirty = false;
    }
}

impl Default for Dictionary {
    fn default() -> Self {
        Self::new()
    }
}

/// The keys, from 0 (`a`) to 25 (`z`), that type a character.
pub fn keys_of(c: char) -> &'static [u8] {
    const LETTERS: [u8; 26] = {
        let mut letters = [0; 26];
        let mut i = 0;
        while i < 26 {
            letters[i] = i as u8;
            i += 1;
        }
        letters
    };
    // `İ` is lowered to an `i` and a dot of its own, that can be left out.
    let base = match c.to_lowercase().next().unwrap_or(c) {
        c @ 'a'..='z' => c,
        'à' | 'â' | 'ä' | 'á' | 'ã' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'ď' | 'đ' | 'ð' => 'd',
        'é' | 'è' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ĥ' | 'ħ' => 'h',
        'î' | 'ï' | 'í' | 'ì' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => 'i',
        'ĵ' => 'j',
        'ķ' => 'k',
        'ĺ' | 'ļ' | 'ľ' | 'ł' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'ô' | 'ö' | 'ó' | 'ò' | 'õ' | 'ø' | 'ō' | 'ŏ' | 'ő' => 'o',
        'ŕ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => 's',
        'ţ' | 'ť' | 'ț' => 't',
        'ù' | 'û' | 'ü' | 'ú' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ŵ' => 'w',
        'ÿ' | 'ý' | 'ŷ' | 'ȳ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        'œ' => return &[14, 4],
        'æ' => return &[0, 4],
        'ß' => return &[18, 18],
        'þ' => return &[19, 7],
        _ => return &[],
    };
    std::slice::from_ref(&LETTERS[(base as u8 - b'a') as usize])
}

/// The keys that type a word, ignoring accents, case and punctuation.
pub fn fold(text: &str) -> Vec<u8> {
    text.chars().flat_map(keys_of).copied().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn letters(text: &str) -> Vec<u8> {
        text.bytes().map(|b| b - b'a').collect()
    }

    #[test]
    fn folding_ignores_accents_case_and_punctuation() {
        assert_eq!(fold("Été"), letters("ete"));
        assert_eq!(fold("aujourd'hui"), letters("aujourdhui"));
        assert_eq!(fold("cœur"), letters("coeur"));
        assert_eq!(fold("ŁÓDŹ İstanbul ığdır"), letters("lodzistanbuligdir"));
        assert_eq!(fold("123 !"), []);
    }

    #[test]
    fn words_with_the_same_path_share_it() {
        let dictionary = Dictionary::parse("elle\t600\nele\t100\nété\t500\nete\t100\n");
        assert_eq!(dictionary.len(), 4);
        assert_eq!(dictionary.paths.len(), 2);
    }

    #[test]
    fn unknown_words_are_learned_on_second_use_and_survive_a_restart() {
        let mut dictionary = Dictionary::parse("bonjour\t500\n");
        dictionary.learn("egui");
        assert!(dictionary.find("egui").is_none());
        dictionary.learn("egui");
        dictionary.learn("bonjour");
        assert!(dictionary.find("egui").is_some());

        let saved = dictionary.take_learned().unwrap();
        assert!(dictionary.take_learned().is_none());
        let mut restarted = Dictionary::parse("bonjour\t500\n");
        restarted.load_learned(&saved);
        assert!(restarted.find("egui").is_some());
        assert!(restarted.word(restarted.find("bonjour").unwrap()).zipf() > 5.0);
        assert!(restarted.take_learned().is_none());
    }

    #[test]
    fn numbers_and_single_letters_are_never_learned() {
        let mut dictionary = Dictionary::new();
        for _ in 0..3 {
            dictionary.learn("x");
            dictionary.learn("code1234");
        }
        assert!(dictionary.is_empty());
        assert_eq!(dictionary.take_learned().as_deref(), None);
    }
}
