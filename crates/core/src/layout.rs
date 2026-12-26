//! Key positions and actions.

use crate::dictionary::keys_of;
use crate::geometry::{Point, Rect};
use crate::language::Language;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LayoutKind {
    #[default]
    Azerty,
    Qwerty,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Letters,
    Symbols,
    MoreSymbols,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Char(char),
    Space,
    Enter,
    Backspace,
    Shift,
    Show(Page),
    Settings,
}

#[derive(Clone, Debug)]
pub struct Key {
    pub action: Action,
    /// Touch area. Keys touch each other: the gaps are only drawn.
    pub rect: Rect,
    /// Offered on a long press, the first one being preselected.
    pub alternatives: Vec<Action>,
}

#[derive(Clone, Debug)]
pub struct Layout {
    pub keys: Vec<Key>,
    pub page: Page,
    pub size: Point,
    /// Width of a letter key: the natural unit for distances on the keyboard.
    pub unit: f32,
    /// Centers of the keys from `a` to `z`.
    pub letters: [Point; 26],
}

const ROWS: f32 = 4.0;
/// Every row is this many letter keys wide.
const COLUMNS: f32 = 10.0;

type Spec = (Action, f32);

impl Layout {
    pub fn new(kind: LayoutKind, page: Page, width: f32, key_height: f32) -> Self {
        let rows = match (page, kind) {
            (Page::Letters, LayoutKind::Azerty) => {
                letter_rows("azertyuiop", "qsdfghjklm", "wxcvbn'")
            }
            (Page::Letters, LayoutKind::Qwerty) => {
                letter_rows("qwertyuiop", "asdfghjkl", "zxcvbnm")
            }
            (Page::Symbols, _) => {
                symbol_rows("1234567890", "@#€_&-+()/", "*\"':;!?", Page::MoreSymbols)
            }
            (Page::MoreSymbols, _) => {
                symbol_rows("~`|•√π÷×§∆", "£$¥^°={}\\%", "©®™[]<>", Page::Symbols)
            }
        };
        let unit = width / COLUMNS;
        let mut keys = Vec::with_capacity(40);
        let mut letters = [Point::default(); 26];
        for (row, specs) in rows.iter().enumerate() {
            let total: f32 = specs.iter().map(|(_, w)| w).sum();
            let mut x = (width - total * unit) / 2.0;
            let y = row as f32 * key_height;
            for &(action, weight) in specs {
                let rect = Rect {
                    min: Point::new(x, y),
                    max: Point::new(x + weight * unit, y + key_height),
                };
                if let Action::Char(c @ 'a'..='z') = action {
                    letters[(c as u8 - b'a') as usize] = rect.center();
                }
                keys.push(Key { action, rect, alternatives: Vec::new() });
                x += weight * unit;
            }
        }
        let size = Point::new(width, ROWS * key_height);
        Self { keys, page, size, unit, letters }.with_accents(Language::default())
    }

    /// Offers the accents of a language on long presses.
    pub fn with_accents(mut self, language: Language) -> Self {
        for key in &mut self.keys {
            key.alternatives = alternatives(key.action, key.rect.min.y == 0.0, language);
        }
        self
    }

    /// The key under `p`, or the closest one: a touch never falls in a gap.
    pub fn key_at(&self, p: Point) -> usize {
        let distance = |i: &usize| self.keys[*i].rect.distance_sq(p);
        (0..self.keys.len())
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
            .expect("a layout always has keys")
    }
}

fn chars(text: &str) -> impl Iterator<Item = Spec> + '_ {
    text.chars().map(|c| (Action::Char(c), 1.0))
}

fn letter_rows(top: &str, middle: &str, bottom: &str) -> [Vec<Spec>; 4] {
    let mut third = vec![(Action::Shift, 1.5)];
    third.extend(chars(bottom));
    third.push((Action::Backspace, 1.5));
    [chars(top).collect(), chars(middle).collect(), third, space_row(Page::Symbols)]
}

fn symbol_rows(top: &str, middle: &str, bottom: &str, other: Page) -> [Vec<Spec>; 4] {
    let mut third = vec![(Action::Show(other), 1.5)];
    third.extend(chars(bottom));
    third.push((Action::Backspace, 1.5));
    [chars(top).collect(), chars(middle).collect(), third, space_row(Page::Letters)]
}

fn space_row(other: Page) -> Vec<Spec> {
    vec![
        (Action::Show(other), 1.5),
        (Action::Char(','), 1.0),
        (Action::Space, 5.0),
        (Action::Char('.'), 1.0),
        (Action::Enter, 1.5),
    ]
}

fn alternatives(action: Action, top_row: bool, language: Language) -> Vec<Action> {
    let Action::Char(c) = action else { return Vec::new() };
    if c.is_ascii_lowercase() {
        let typed_by_key = |accent: &char| keys_of(*accent).first() == Some(&(c as u8 - b'a'));
        let mut list: Vec<_> = language.accents().chars().filter(typed_by_key).collect();
        if c == 'e' {
            list.push('€');
        }
        if top_row {
            // `ÿ` is too rare to come before the digit.
            let position = if list == ['ÿ'] { 0 } else { list.len() };
            list.splice(position..position, digit_above(c));
        }
        return list.into_iter().map(Action::Char).collect();
    }
    let others = match c {
        '\'' => "’\"«»",
        '.' => "?!…:;",
        ',' => return vec![Action::Settings],
        '-' => "–—",
        '(' => "[{<",
        ')' => "]}>",
        '0' => "°",
        '1' => "¹",
        '2' => "²",
        '3' => "³",
        _ => "",
    };
    others.chars().map(Action::Char).collect()
}

/// Both layouts have ten letters on the top row, numbered from the left.
fn digit_above(c: char) -> Option<char> {
    ["azertyuiop", "qwertyuiop"].iter().find_map(|row| {
        let column = row.find(c)? as u8;
        Some((b'0' + (column + 1) % 10) as char)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_fills_its_area_without_overlap() {
        for kind in [LayoutKind::Azerty, LayoutKind::Qwerty] {
            for page in [Page::Letters, Page::Symbols, Page::MoreSymbols] {
                let layout = Layout::new(kind, page, 400.0, 50.0);
                assert_eq!(layout.size, Point::new(400.0, 200.0));
                for (i, key) in layout.keys.iter().enumerate() {
                    assert!(key.rect.min.x >= -0.01 && key.rect.max.x <= 400.01);
                    assert_eq!(layout.key_at(key.rect.center()), i);
                }
            }
        }
    }

    #[test]
    fn touches_outside_of_every_key_go_to_the_closest_one() {
        let layout = Layout::new(LayoutKind::Qwerty, Page::Letters, 400.0, 50.0);
        // The second QWERTY row is centered and leaves a gap left of `a`.
        let key = &layout.keys[layout.key_at(Point::new(2.0, 75.0))];
        assert_eq!(key.action, Action::Char('a'));
        let key = &layout.keys[layout.key_at(Point::new(200.0, 900.0))];
        assert_eq!(key.action, Action::Space);
    }

    #[test]
    fn long_press_offers_accents_first_then_the_digit() {
        let layout = Layout::new(LayoutKind::Azerty, Page::Letters, 400.0, 50.0);
        let of = |c| {
            let key = layout.keys.iter().find(|k| k.action == Action::Char(c)).unwrap();
            key.alternatives.clone()
        };
        assert_eq!(of('e')[0], Action::Char('é'));
        assert_eq!(of('e').last(), Some(&Action::Char('3')));
        assert_eq!(of('z'), [Action::Char('2')]);
        assert_eq!(of('y'), [Action::Char('6'), Action::Char('ÿ')]);
        assert_eq!(of('p'), [Action::Char('0')]);
        assert_eq!(of(','), [Action::Settings]);
    }
}
