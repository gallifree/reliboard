//! Turns key presses and glides into edits for the host application.
//!
//! The word being written is *composed*: shown in the application but still
//! free to change. It is committed once followed by something else.
//!
//! Spaces after a glided or chosen word are written late, when the next word
//! starts. This way punctuation always sticks to the word, and there is never a
//! trailing space to remove.

use crate::dictionary::{Dictionary, WordId, fold, keys_of};
use crate::geometry::Point;
use crate::glide::GlideDecoder;
use crate::layout::{Action, Layout, Page};
use crate::tap::{self, Tap};

/// What the host application has to do, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    /// Replaces the composed text, if any, with this text.
    Compose(String),
    /// Writes this text for good, in place of the composed text.
    Commit(String),
    /// Behaves like the backspace key: may delete a selection or an emoji.
    Backspace,
    /// Removes exactly this many characters before the cursor.
    Delete(usize),
    /// Moves the cursor by this many characters.
    MoveCursor(i32),
    Enter,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FieldKind {
    #[default]
    Text,
    /// No automatic capitals or corrections: addresses, search terms, names.
    Literal,
    /// Nothing is suggested, remembered or composed: passwords, terminals.
    Private,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shift {
    #[default]
    Off,
    /// For one letter, at the start of a sentence.
    Automatic,
    /// For one letter, because the user asked.
    Once,
    Locked,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion {
    pub text: String,
    /// Whether the word will be used if the user simply goes on.
    pub selected: bool,
}

impl Edit {
    /// Compact text form, for hosts that are not written in Rust: one letter
    /// for the kind of edit, then its argument.
    pub fn encode(&self) -> String {
        match self {
            Self::Compose(text) => format!("p{text}"),
            Self::Commit(text) => format!("c{text}"),
            Self::Backspace => "b".to_owned(),
            Self::Delete(count) => format!("d{count}"),
            Self::MoveCursor(by) => format!("m{by}"),
            Self::Enter => "e".to_owned(),
        }
    }

    /// Several edits in one string.
    pub fn encode_all(edits: &[Self]) -> String {
        edits.iter().map(Self::encode).collect::<Vec<_>>().join("\u{1f}")
    }
}

/// A correction that backspace can still undo.
struct Correction {
    typed: String,
    /// Length in characters of what was committed, separator included.
    committed: usize,
}

/// How many characters are remembered before the cursor.
const CONTEXT: usize = 64;
const SUGGESTIONS: usize = 3;
/// A correction that would change more than this is only suggested.
const MAX_CORRECTION: f32 = 5.0;
/// What is written before an apostrophe and does not belong to the word.
const ELISIONS: [&str; 13] =
    ["l", "d", "j", "n", "s", "c", "m", "t", "qu", "jusqu", "lorsqu", "puisqu", "quelqu"];

pub struct Editor {
    pub dictionary: Dictionary,
    decoder: GlideDecoder,
    /// Key centers in key widths, for the tap corrector.
    letters: [Point; 26],
    unit: f32,
    pub autocorrect: bool,

    kind: FieldKind,
    learning: bool,
    shift: Shift,
    /// End of the text before the cursor, composed text excluded.
    before: String,
    composed: String,
    taps: Vec<Tap>,
    glided: bool,
    space_due: bool,
    /// The user insisted on this spelling.
    trusted: bool,
    correction: Option<Correction>,
    suggestions: Vec<Suggestion>,
    edits: Vec<Edit>,
}

impl Editor {
    pub fn new(dictionary: Dictionary, letters: &Layout) -> Self {
        let decoder = GlideDecoder::new(&dictionary, letters);
        let mut editor = Self {
            dictionary,
            decoder,
            letters: [Point::default(); 26],
            unit: 1.0,
            autocorrect: true,
            kind: FieldKind::Text,
            learning: true,
            shift: Shift::Off,
            before: String::new(),
            composed: String::new(),
            taps: Vec::new(),
            glided: false,
            space_due: false,
            trusted: false,
            correction: None,
            suggestions: Vec::new(),
            edits: Vec::new(),
        };
        editor.set_geometry(letters);
        editor
    }

    /// Writes in another language from now on.
    pub fn set_dictionary(&mut self, dictionary: Dictionary, letters: &Layout) {
        self.finish_word();
        self.correction = None;
        self.dictionary = dictionary;
        self.set_layout(letters);
    }

    /// To be called whenever the page of letters changes shape.
    pub fn set_layout(&mut self, letters: &Layout) {
        self.decoder = GlideDecoder::new(&self.dictionary, letters);
        self.set_geometry(letters);
    }

    fn set_geometry(&mut self, layout: &Layout) {
        debug_assert_eq!(layout.page, Page::Letters);
        self.unit = layout.unit;
        self.letters = layout.letters.map(|p| self.scale(p));
    }

    fn scale(&self, p: Point) -> Point {
        Point::new(p.x / self.unit, p.y / self.unit)
    }

    /// Starts writing in a field. `learning` is off in private browsing.
    pub fn start(&mut self, kind: FieldKind, before: &str, learning: bool) {
        self.kind = kind;
        self.learning = learning && kind != FieldKind::Private;
        self.shift = Shift::Off;
        self.edits.clear();
        self.move_to(before);
    }

    /// The cursor moved without us: forget the current word.
    pub fn move_to(&mut self, before: &str) {
        self.clear_word();
        self.space_due = false;
        self.correction = None;
        self.before.clear();
        self.remember(before);
        self.update_shift();
    }

    /// Compares notes with the application: `before` is the text it has before
    /// the cursor, composed text included. If something else than our edits
    /// changed it, starts afresh from there and returns true.
    ///
    /// `before` must have at least 128 characters, or all there is.
    pub fn sync(&mut self, before: &str) -> bool {
        if self.kind == FieldKind::Private {
            return false;
        }
        let known = !self.before.is_empty() || !self.composed.is_empty();
        let expected =
            before.strip_suffix(&self.composed).is_some_and(|rest| rest.ends_with(&self.before));
        if expected && (known || before.is_empty()) {
            return false;
        }
        self.move_to(before);
        true
    }

    pub fn shift(&self) -> Shift {
        self.shift
    }

    pub fn suggestions(&self) -> &[Suggestion] {
        &self.suggestions
    }

    pub fn is_private(&self) -> bool {
        self.kind == FieldKind::Private
    }

    pub fn take_edits(&mut self) -> Vec<Edit> {
        std::mem::take(&mut self.edits)
    }

    /// `point` is where the finger landed on the page of letters, if it did.
    pub fn press(&mut self, action: Action, point: Option<Point>) {
        let correction = self.correction.take();
        match action {
            Action::Char(c) => self.press_char(c, point),
            Action::Space => self.press_space(),
            Action::Backspace => self.press_backspace(correction),
            Action::Enter => {
                self.finish_word();
                self.space_due = false;
                self.edits.push(Edit::Enter);
                self.remember("\n");
            }
            Action::Shift => {
                self.shift = match self.shift {
                    Shift::Off => Shift::Once,
                    Shift::Once => Shift::Locked,
                    Shift::Automatic | Shift::Locked => Shift::Off,
                }
            }
            Action::Show(_) | Action::Settings => {}
        }
    }

    pub fn move_cursor(&mut self, by: i32) {
        self.finish_word();
        self.space_due = false;
        // The next `sync` will tell what is before the cursor.
        self.before.clear();
        self.edits.push(Edit::MoveCursor(by));
    }

    /// Best guess for an unfinished glide, to show while the finger moves.
    pub fn preview_glide(&self, trace: &[Point]) -> Option<String> {
        let best = self.decoder.decode(&self.dictionary, trace, 1);
        Some(self.capitalized(best.first()?.word))
    }

    /// Writes the word glided over the page of letters. Returns false if the
    /// trace is no known word.
    pub fn glide(&mut self, trace: &[Point]) -> bool {
        let found = self.decoder.decode(&self.dictionary, trace, SUGGESTIONS);
        let mut texts: Vec<_> = found.iter().map(|c| self.capitalized(c.word)).collect();
        if texts.is_empty() {
            return false;
        }
        self.correction = None;
        self.finish_word();
        self.write_due_space();
        texts.dedup();
        self.composed = texts[0].clone();
        self.glided = true;
        self.suggestions = texts
            .into_iter()
            .enumerate()
            .map(|(i, text)| Suggestion { text, selected: i == 0 })
            .collect();
        self.edits.push(Edit::Compose(self.composed.clone()));
        self.release_shift();
        true
    }

    /// Uses a suggestion instead of the current word.
    pub fn choose(&mut self, index: usize) {
        let Some(suggestion) = self.suggestions.get(index) else { return };
        let text = suggestion.text.clone();
        self.commit_word(text);
        self.space_due = true;
        self.update_shift();
    }

    fn press_char(&mut self, c: char, point: Option<Point>) {
        let keys = keys_of(c);
        let joins = matches!(c, '\'' | '’' | '-') || c.is_numeric();
        if self.kind == FieldKind::Private {
            let c = self.shifted(c);
            self.commit(c);
            self.release_shift();
        } else if !keys.is_empty() || c.is_alphabetic() {
            if self.glided {
                self.finish_word();
            }
            self.write_due_space();
            let text = self.shifted(c);
            self.composed.push_str(&text);
            // Only a letter that is on the page of letters can be a near miss.
            let point = point.filter(|_| c.is_ascii_lowercase()).map(|p| self.scale(p));
            self.taps.extend(keys.iter().map(|&letter| Tap { letter, point }));
            self.release_shift();
            self.edits.push(Edit::Compose(self.composed.clone()));
            self.suggest();
        } else if joins && !self.composed.is_empty() && !self.glided {
            self.composed.push(c);
            let elided = self.composed.trim_end_matches(['\'', '’']).to_lowercase();
            if c != '-' && ELISIONS.contains(&elided.as_str()) {
                // « l' » is done: what comes next is a word of its own.
                let text = std::mem::take(&mut self.composed);
                self.clear_word();
                self.commit(text);
            } else {
                self.edits.push(Edit::Compose(self.composed.clone()));
                self.suggest();
            }
        } else {
            let closes_word =
                matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | '…' | ')' | '"' | '»');
            let due = self.kind == FieldKind::Text && (self.glided || self.space_due);
            if due && (c.is_numeric() || matches!(c, '(' | '[' | '{' | '«' | '#')) {
                self.finish_word();
                self.write_due_space();
            }
            self.end_word(closes_word, &c.to_string());
            // The punctuation sticks to the word, the next word does not.
            self.space_due = due && closes_word;
            self.update_shift();
        }
    }

    fn press_space(&mut self) {
        let ends_sentence = {
            let mut last = self.before.chars().rev();
            self.composed.is_empty()
                && self.kind == FieldKind::Text
                && last.next() == Some(' ')
                && last.next().is_some_and(char::is_alphanumeric)
        };
        self.space_due = false;
        if ends_sentence {
            self.edits.push(Edit::Delete(1));
            self.before.pop();
            self.commit(". ".to_owned());
            self.update_shift();
        } else {
            self.end_word(true, " ");
        }
    }

    fn press_backspace(&mut self, correction: Option<Correction>) {
        self.space_due = false;
        if let Some(Correction { typed, committed }) = correction {
            self.edits.push(Edit::Delete(committed));
            for _ in 0..committed {
                self.before.pop();
            }
            self.taps = typed
                .chars()
                .flat_map(keys_of)
                .map(|&letter| Tap { letter, point: None })
                .collect();
            self.composed = typed;
            self.trusted = true;
            self.edits.push(Edit::Compose(self.composed.clone()));
            self.suggest();
        } else if self.composed.is_empty() {
            self.before.pop();
            self.edits.push(Edit::Backspace);
        } else if self.glided {
            // A wrong glide is wrong as a whole.
            self.clear_word();
            self.edits.push(Edit::Compose(String::new()));
        } else {
            let removed = self.composed.pop().map_or(0, |c| keys_of(c).len());
            self.taps.truncate(self.taps.len() - removed);
            self.edits.push(Edit::Compose(self.composed.clone()));
            self.suggest();
        }
        self.update_shift();
    }

    /// Finishes the current word and writes `separator` after it.
    fn end_word(&mut self, may_correct: bool, separator: &str) {
        let correction = self
            .suggestions
            .iter()
            .find(|s| may_correct && !self.glided && s.selected && s.text != self.composed)
            .map(|s| s.text.clone());
        if let Some(text) = correction {
            let committed = text.chars().count() + separator.chars().count();
            let typed = std::mem::take(&mut self.composed);
            self.commit_word(text);
            self.correction = Some(Correction { typed, committed });
        } else {
            self.finish_word();
        }
        self.space_due = false;
        self.commit(separator.to_owned());
        self.update_shift();
    }

    /// Commits the current word as it is, if there is one.
    fn finish_word(&mut self) {
        if !self.composed.is_empty() {
            let glided = self.glided;
            let text = std::mem::take(&mut self.composed);
            self.commit_word(text);
            self.space_due = glided;
        }
    }

    fn commit_word(&mut self, text: String) {
        if self.learning {
            self.dictionary.learn(&text);
            self.decoder.sync(&self.dictionary);
        }
        self.clear_word();
        self.commit(text);
    }

    fn commit(&mut self, text: String) {
        self.remember(&text);
        self.edits.push(Edit::Commit(text));
    }

    fn write_due_space(&mut self) {
        if std::mem::take(&mut self.space_due) {
            self.commit(" ".to_owned());
        }
    }

    fn clear_word(&mut self) {
        self.composed.clear();
        self.taps.clear();
        self.suggestions.clear();
        self.glided = false;
        self.trusted = false;
    }

    fn remember(&mut self, text: &str) {
        if self.kind != FieldKind::Private {
            self.before.push_str(text);
            self.trim_context();
        }
    }

    fn trim_context(&mut self) {
        if let Some((start, _)) = self.before.char_indices().rev().nth(CONTEXT) {
            self.before.drain(..start);
        }
    }

    fn suggest(&mut self) {
        self.suggestions.clear();
        if self.composed.is_empty() {
            return;
        }
        let found = tap::search(&self.dictionary, &self.letters, &self.taps, SUGGESTIONS + 1);
        let typed = self.composed.clone();
        let known = self.dictionary.find(&typed).is_some();
        let has_digits = typed.contains(char::is_numeric);

        let mut correct = self.autocorrect
            && self.kind == FieldKind::Text
            && !self.trusted
            && !known
            && !has_digits;
        let single = typed.chars().count() == 1;
        for m in &found {
            let text = self.like_typed(m.word);
            if text == typed || self.suggestions.iter().any(|s| s.text == text) {
                continue;
            }
            // Only the best match is worth imposing, and only if it is a whole
            // word that keeps the accents the user took care to write.
            let selected = correct
                && !m.completion
                && m.distance <= MAX_CORRECTION
                // A letter alone is only given its accent or capital, as in « I ».
                && (!single || fold(&text) == fold(&typed))
                && keeps_accents(&typed, &text);
            correct = false;
            self.suggestions.push(Suggestion { text, selected });
        }
        let corrected = self.suggestions.iter().any(|s| s.selected);
        // What was typed always stays within reach.
        self.suggestions
            .insert(usize::from(corrected), Suggestion { text: typed, selected: !corrected });
        self.suggestions.truncate(SUGGESTIONS);
    }

    /// A word with the capitals of the text being typed.
    fn like_typed(&self, word: WordId) -> String {
        let text = &self.dictionary.word(word).text;
        let mut letters = self.composed.chars().filter(|c| c.is_alphabetic());
        let first = letters.next().is_some_and(char::is_uppercase);
        let rest = letters.clone().next().is_some() && letters.all(char::is_uppercase);
        match (first, rest) {
            (true, true) => text.to_uppercase(),
            (true, false) => capitalize(text),
            _ => text.to_string(),
        }
    }

    /// A word with the capitals that the shift key asks for.
    fn capitalized(&self, word: WordId) -> String {
        let text = &self.dictionary.word(word).text;
        match self.shift {
            Shift::Off => text.to_string(),
            Shift::Automatic | Shift::Once => capitalize(text),
            Shift::Locked => text.to_uppercase(),
        }
    }

    fn shifted(&self, c: char) -> String {
        match self.shift {
            Shift::Off => c.to_string(),
            // `ß` would become two letters.
            _ if c.to_uppercase().count() > 1 => c.to_string(),
            _ => c.to_uppercase().to_string(),
        }
    }

    fn release_shift(&mut self) {
        if self.shift != Shift::Locked {
            self.shift = Shift::Off;
        }
    }

    /// Puts a capital at the start of sentences.
    fn update_shift(&mut self) {
        if !matches!(self.shift, Shift::Off | Shift::Automatic) {
            return;
        }
        let trimmed = self.before.trim_end();
        let after_blank = trimmed.len() < self.before.len() || self.space_due;
        let starts = self.kind == FieldKind::Text
            && self.composed.is_empty()
            && (trimmed.is_empty()
                || self.before.ends_with('\n')
                || (after_blank && trimmed.ends_with(['.', '!', '?', '…'])));
        self.shift = if starts { Shift::Automatic } else { Shift::Off };
    }
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

fn keeps_accents(typed: &str, text: &str) -> bool {
    let lower = text.to_lowercase();
    typed
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphabetic() && !c.is_ascii())
        .all(|c| lower.contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::LayoutKind;

    const WORDS: &str = "bonjour\t512\nbon\t590\nbonne\t570\nété\t622\nêtre\t630\nc'est\t660\n\
        est\t725\nétat\t530\nclavier\t411\nsalut\t480\ntu\t650\nvas\t530\nça\t640\nca\t200\n\
        va\t600\nParis\t540\nun\t700\nle\t735\nmonde\t590\n";

    /// Plays the part of the application.
    struct Host {
        editor: Editor,
        layout: Layout,
        text: String,
        composed: usize,
    }

    impl Host {
        fn new() -> Self {
            let layout = Layout::new(LayoutKind::Azerty, Page::Letters, 400.0, 54.0);
            let mut editor = Editor::new(Dictionary::parse(WORDS), &layout);
            editor.start(FieldKind::Text, "", true);
            Self { editor, layout, text: String::new(), composed: 0 }
        }

        fn apply(&mut self) {
            for edit in self.editor.take_edits() {
                let end = self.text.chars().count();
                let mut keep = |n: usize| self.text = self.text.chars().take(n).collect();
                match edit {
                    Edit::Compose(text) => {
                        keep(end - self.composed);
                        self.composed = text.chars().count();
                        self.text.push_str(&text);
                    }
                    Edit::Commit(text) => {
                        keep(end - self.composed);
                        self.composed = 0;
                        self.text.push_str(&text);
                    }
                    Edit::Backspace => keep(end.saturating_sub(1)),
                    Edit::Delete(n) => {
                        assert_eq!(self.composed, 0, "would delete the composed text");
                        keep(end - n);
                    }
                    Edit::Enter => self.text.push('\n'),
                    Edit::MoveCursor(_) => {}
                }
            }
        }

        fn press(&mut self, action: Action) -> &str {
            let key = self.layout.keys.iter().find(|k| k.action == action);
            let point = key.map(|k| k.rect.center());
            self.editor.press(action, point);
            self.apply();
            &self.text
        }

        fn typed(&mut self, text: &str) -> &str {
            for c in text.chars() {
                match c {
                    ' ' => self.press(Action::Space),
                    '\n' => self.press(Action::Enter),
                    '<' => self.press(Action::Backspace),
                    '^' => self.press(Action::Shift),
                    c => self.press(Action::Char(c)),
                };
            }
            &self.text
        }

        fn glided(&mut self, word: &str) -> &str {
            let keys = crate::dictionary::fold(word);
            let corners: Vec<_> = keys.iter().map(|&k| self.layout.letters[k as usize]).collect();
            assert!(self.editor.glide(&corners), "{word} was not recognized");
            self.apply();
            &self.text
        }
    }

    #[test]
    fn sentences_get_capitals_accents_and_corrections() {
        assert_eq!(Host::new().typed("bonjoir. cest le clvaier"), "Bonjour. C'est le clvaier");
        assert_eq!(Host::new().typed("cest le clvaier "), "C'est le clavier ");
    }

    #[test]
    fn valid_words_are_left_alone() {
        assert_eq!(Host::new().typed("bon le ca "), "Bon le ca ");
    }

    #[test]
    fn backspace_undoes_a_correction_and_it_stays_undone() {
        let mut host = Host::new();
        assert_eq!(host.typed("le bonjoir "), "Le bonjour ");
        assert_eq!(host.typed("<"), "Le bonjoir");
        assert_eq!(host.typed(" "), "Le bonjoir ");
    }

    #[test]
    fn backspace_only_undoes_right_after_the_correction() {
        assert_eq!(Host::new().typed("bonjoir le<<<"), "Bonjour");
    }

    #[test]
    fn elided_words_are_corrected_on_their_own() {
        assert_eq!(Host::new().typed("l'etat "), "L'état ");
    }

    #[test]
    fn glided_words_are_separated_and_punctuation_sticks() {
        let mut host = Host::new();
        host.glided("bonjour");
        assert_eq!(host.glided("monde"), "Bonjour monde");
        assert_eq!(host.typed("! "), "Bonjour monde! ");
        host.glided("clavier");
        assert_eq!(host.typed("un"), "Bonjour monde! Clavier un");
    }

    #[test]
    fn glides_go_on_after_punctuation() {
        let mut host = Host::new();
        host.glided("bonjour");
        host.typed(",");
        host.glided("monde");
        host.typed(".");
        assert_eq!(host.glided("salut"), "Bonjour, monde. Salut");
        assert_eq!(host.typed("("), "Bonjour, monde. Salut (");
        assert_eq!(host.glided("clavier"), "Bonjour, monde. Salut (clavier");
        assert_eq!(host.typed("3"), "Bonjour, monde. Salut (clavier 3");
    }

    #[test]
    fn a_space_after_a_glide_is_not_doubled() {
        let mut host = Host::new();
        host.glided("bonjour");
        host.typed(" ");
        assert_eq!(host.glided("monde"), "Bonjour monde");
    }

    #[test]
    fn a_glide_after_an_apostrophe_sticks_to_it() {
        let mut host = Host::new();
        host.typed("l'");
        assert_eq!(host.glided("état"), "L'état");
    }

    #[test]
    fn backspace_removes_a_whole_glided_word() {
        let mut host = Host::new();
        host.glided("bonjour");
        host.glided("monde");
        assert_eq!(host.typed("<"), "Bonjour ");
        assert_eq!(host.glided("clavier"), "Bonjour clavier");
    }

    #[test]
    fn another_suggestion_replaces_a_glided_word() {
        let mut host = Host::new();
        host.glided("bonne");
        let other = host.editor.suggestions()[1].text.clone();
        host.editor.choose(1);
        host.apply();
        assert_eq!(host.text, other);
        assert_eq!(host.typed("le"), format!("{other} le"));
    }

    #[test]
    fn a_double_space_ends_the_sentence() {
        assert_eq!(Host::new().typed("salut  tu vas"), "Salut. Tu vas");
    }

    #[test]
    fn shift_cycles_and_locks() {
        assert_eq!(Host::new().typed("^bon ^^est ^le"), "bon EST le");
        assert_eq!(Host::new().typed("a ^b"), "A B");
    }

    #[test]
    fn capitals_are_kept_when_correcting() {
        assert_eq!(Host::new().typed("^^^etat paris "), "ÉTAT PARIS ");
        assert_eq!(Host::new().typed("va paris "), "Va Paris ");
    }

    #[test]
    fn private_fields_are_written_as_is_and_never_learned() {
        let mut host = Host::new();
        host.editor.start(FieldKind::Private, "", true);
        assert_eq!(host.typed("bonjoir bonjoir a1"), "bonjoir bonjoir a1");
        assert!(host.editor.suggestions().is_empty());
        assert_eq!(host.editor.dictionary.take_learned(), None);
    }

    #[test]
    fn addresses_are_not_corrected() {
        let mut host = Host::new();
        host.editor.start(FieldKind::Literal, "", true);
        assert_eq!(host.typed("bonjoir.monde@etat.fr "), "bonjoir.monde@etat.fr ");
    }

    #[test]
    fn changes_made_by_the_application_are_noticed() {
        let mut host = Host::new();
        host.typed("bonjour le mon");
        let text = host.text.clone();
        assert!(!host.editor.sync(&text), "nothing changed but what we did");
        assert_eq!(host.typed("de"), "Bonjour le monde");

        // The message was sent and the field emptied.
        assert!(host.editor.sync(""));
        assert!(!host.editor.sync(""));
        assert!(host.editor.suggestions().is_empty());
        assert_eq!(host.editor.shift(), Shift::Automatic);

        // The user put the cursor somewhere else.
        assert!(host.editor.sync("Bonjour"));
        assert_eq!(host.editor.shift(), Shift::Off);
        host.editor.move_cursor(-2);
        assert!(host.editor.sync("Bonjo"));
    }

    #[test]
    fn new_words_can_be_glided_once_learned() {
        let mut host = Host::new();
        host.typed("le wayland");
        host.typed("<<<<<<<");
        host.editor.dictionary.learn("wayland");
        host.editor.dictionary.learn("wayland");
        host.editor.decoder.sync(&host.editor.dictionary);
        assert_eq!(host.glided("wayland"), "Le wayland");
    }
}
