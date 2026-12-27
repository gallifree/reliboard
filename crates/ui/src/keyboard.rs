//! What each finger is doing, and what comes out of it.

use egui::{Pos2, Rect, Vec2, pos2, vec2};
use keyboard_core::{
    Action, Dictionary, Edit, Editor, FieldKind, Language, Layout, Page, Point, Settings,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Down,
    Move,
    Up,
    /// The system took the finger over, for instance for a back gesture.
    Cancel,
}

/// What the enter key does in the current field.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EnterIcon {
    #[default]
    NewLine,
    Search,
    Send,
    Next,
    Done,
}

/// Whether the dictionary of a language is on the device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Status {
    Missing,
    Downloading,
    Failed,
    Installed,
}

/// Height of the suggestion bar, in points.
pub(crate) const BAR: f32 = 44.0;

const LONG_PRESS: f64 = 0.32;
const REPEAT_DELAY: f64 = 0.4;
const REPEAT_INTERVAL: f64 = 0.05;
/// How far a finger goes before its tap becomes a glide, in key widths.
const GLIDE_START: f32 = 0.6;
const SPACE_START: f32 = 0.7;
const CURSOR_STEP: f32 = 0.3;
/// How long a finished glide stays visible.
pub(crate) const TRAIL_FADE: f64 = 0.18;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Gesture {
    /// On a key. May still become something else.
    Tap {
        key: usize,
    },
    Glide,
    /// Choosing among the alternatives of a key.
    Popup {
        key: usize,
        selected: usize,
    },
    /// Holding backspace.
    Repeat {
        key: usize,
        next: f64,
    },
    /// Moving the cursor from the space bar.
    Cursor {
        key: usize,
        anchor: f32,
    },
    /// Swiping the space bar, to write in another language.
    Language {
        key: usize,
        next: Language,
    },
    Suggestion {
        slot: usize,
    },
    SettingsButton,
    /// Already dealt with: waiting for the finger to leave.
    Done,
}

pub(crate) struct Touch {
    id: u64,
    start: Pos2,
    since: f64,
    pub(crate) position: Pos2,
    pub(crate) trace: Vec<Point>,
    pub(crate) gesture: Gesture,
}

pub struct Keyboard {
    pub editor: Editor,
    settings: Settings,
    /// The page of letters, always up to date: glides are decoded on it.
    letters: Layout,
    pub(crate) layout: Layout,
    pub(crate) touches: Vec<Touch>,
    pub(crate) enter: EnterIcon,

    /// Word shown while gliding, and the length of trace it was computed for.
    pub(crate) preview: Option<String>,
    previewed: usize,
    /// Last glide, fading out, and when it ended.
    pub(crate) trail: Option<(Vec<Point>, f64)>,

    pub(crate) panel_open: bool,
    /// The list of dictionaries takes the place of the settings.
    pub(crate) dictionaries_open: bool,
    /// Whether the host can download dictionaries: there is no list otherwise.
    pub can_download: bool,
    /// In the order of [`Language::ALL`].
    statuses: [Status; Language::ALL.len()],
    wanted: Option<Language>,
    panel_events: Vec<egui::Event>,
    /// Height being chosen: applied once the finger leaves the slider, for the
    /// keyboard not to move under it.
    pub(crate) pending_height: Option<f32>,
    settings_changed: bool,
    haptic: bool,
}

impl Keyboard {
    pub fn new(dictionary: Dictionary, settings: Settings) -> Self {
        let letters = layout(&settings, Page::Letters, 400.0);
        let mut editor = Editor::new(dictionary, &letters);
        editor.autocorrect = settings.autocorrect;
        Self {
            editor,
            settings,
            layout: letters.clone(),
            letters,
            touches: Vec::new(),
            enter: EnterIcon::default(),
            preview: None,
            previewed: 0,
            trail: None,
            panel_open: false,
            dictionaries_open: false,
            can_download: false,
            statuses: Language::ALL.map(|language| match language {
                Language::French => Status::Installed,
                _ => Status::Missing,
            }),
            wanted: None,
            panel_events: Vec::new(),
            pending_height: None,
            settings_changed: false,
            haptic: false,
        }
    }

    /// Opens on a new field.
    pub fn start(
        &mut self,
        kind: FieldKind,
        page: Page,
        enter: EnterIcon,
        before: &str,
        learning: bool,
    ) {
        self.release_all();
        self.panel_open = false;
        self.enter = enter;
        self.editor.start(kind, before, learning);
        self.show_page(page);
    }

    /// Forgets every finger, for instance when the keyboard is hidden.
    pub fn release_all(&mut self) {
        self.touches.clear();
        self.preview = None;
        self.trail = None;
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn change_settings(&mut self, settings: Settings) {
        if settings == self.settings {
            return;
        }
        self.settings = settings;
        self.settings_changed = true;
        self.editor.autocorrect = self.settings.autocorrect;
        self.rebuild(self.layout.size.x);
    }

    /// The settings to save, when they changed.
    pub fn take_settings(&mut self) -> Option<Settings> {
        std::mem::take(&mut self.settings_changed).then(|| self.settings.clone())
    }

    pub fn set_dictionary(&mut self, dictionary: Dictionary) {
        self.editor.set_dictionary(dictionary, &self.letters);
    }

    pub(crate) fn status(&self, language: Language) -> Status {
        self.statuses[language as usize]
    }

    /// The installed language after the current one, or before it. It is the
    /// current one when there is no other.
    pub(crate) fn neighbour(&self, forward: bool) -> Language {
        let count = Language::ALL.len();
        let step = if forward { 1 } else { count - 1 };
        (1..=count)
            .map(|i| Language::ALL[(self.settings.language as usize + i * step) % count])
            .find(|&language| self.status(language) == Status::Installed)
            .unwrap_or(self.settings.language)
    }

    pub(crate) fn request_download(&mut self, language: Language) {
        self.statuses[language as usize] = Status::Downloading;
        self.wanted = Some(language);
    }

    /// The dictionary to download, once per request.
    pub fn take_download(&mut self) -> Option<Language> {
        self.wanted.take()
    }

    /// Tells whether a dictionary is on the device, after a download or not.
    pub fn set_installed(&mut self, language: Language, installed: bool) {
        self.statuses[language as usize] =
            if installed { Status::Installed } else { Status::Failed };
    }

    pub fn take_edits(&mut self) -> Vec<Edit> {
        self.editor.take_edits()
    }

    /// Whether to give a short vibration.
    pub fn take_haptic(&mut self) -> bool {
        std::mem::take(&mut self.haptic) && self.settings.vibration
    }

    pub(crate) fn take_panel_events(&mut self) -> Vec<egui::Event> {
        std::mem::take(&mut self.panel_events)
    }

    /// In points.
    pub fn height(&self) -> f32 {
        BAR + self.layout.size.y
    }

    /// Where a letter is, in points. Meant for tests and demonstrations.
    pub fn letter_center(&self, letter: char) -> Pos2 {
        let center = self.letters.letters[(letter as u8 - b'a') as usize];
        pos2(center.x, center.y + BAR)
    }

    pub(crate) fn set_width(&mut self, width: f32) {
        if width > 0.0 && (width - self.layout.size.x).abs() > 0.1 {
            self.release_all();
            self.rebuild(width);
        }
    }

    fn rebuild(&mut self, width: f32) {
        self.letters = layout(&self.settings, Page::Letters, width);
        self.layout = layout(&self.settings, self.layout.page, width);
        self.editor.set_layout(&self.letters);
    }

    fn show_page(&mut self, page: Page) {
        if page != self.layout.page {
            self.layout = layout(&self.settings, page, self.layout.size.x);
        }
    }

    pub fn touch(&mut self, id: u64, phase: Phase, position: Pos2, now: f64) {
        if self.panel_open {
            self.touch_panel(phase, position);
            return;
        }
        match phase {
            Phase::Down => self.finger_down(id, position, now),
            Phase::Move => {
                if let Some(index) = self.touches.iter().position(|t| t.id == id) {
                    self.finger_move(index, position, now);
                }
            }
            Phase::Up | Phase::Cancel => {
                if let Some(index) = self.touches.iter().position(|t| t.id == id) {
                    if phase == Phase::Up {
                        self.finger_move(index, position, now);
                    }
                    let touch = self.touches.remove(index);
                    if touch.gesture == Gesture::Glide {
                        self.preview = None;
                    }
                    if phase == Phase::Up {
                        self.finger_up(touch, now);
                    }
                }
            }
        }
    }

    fn finger_down(&mut self, id: u64, position: Pos2, now: f64) {
        self.touches.retain(|t| t.id != id);
        if self.touches.iter().any(|t| t.gesture == Gesture::Glide) {
            // A second finger during a glide is an accident.
            return;
        }
        // Fast typists press a key before they release the previous one: what
        // counts is the order in which keys go down.
        for index in 0..self.touches.len() {
            if let Gesture::Tap { key } = self.touches[index].gesture {
                let start = self.touches[index].start;
                self.touches[index].gesture = Gesture::Done;
                self.press_key(key, start);
            }
        }
        let gesture = if position.y < BAR {
            self.bar_gesture(position)
        } else {
            self.haptic = true;
            let key = self.layout.key_at(on_keys(position));
            if self.layout.keys[key].action == Action::Backspace {
                self.editor.press(Action::Backspace, None);
                Gesture::Repeat { key, next: now + REPEAT_DELAY }
            } else {
                Gesture::Tap { key }
            }
        };
        self.touches.push(Touch {
            id,
            start: position,
            since: now,
            position,
            trace: vec![on_keys(position)],
            gesture,
        });
    }

    fn bar_gesture(&mut self, position: Pos2) -> Gesture {
        if self.editor.suggestions().is_empty() {
            return match self.settings_button().contains(position) {
                true => Gesture::SettingsButton,
                false => Gesture::Done,
            };
        }
        let slot = (position.x / self.layout.size.x * 3.0).clamp(0.0, 2.0) as usize;
        Gesture::Suggestion { slot }
    }

    fn finger_move(&mut self, index: usize, position: Pos2, now: f64) {
        let unit = self.layout.unit;
        let page = self.layout.page;
        let private = self.editor.is_private();
        // As if the names were on a band that follows the finger.
        let next = self.neighbour(position.x < self.touches[index].start.x);
        let current = self.settings.language;
        let touch = &mut self.touches[index];
        touch.position = position;
        let point = on_keys(position);
        if touch.trace.last().is_none_or(|last| last.distance(point) > 0.5) {
            touch.trace.push(point);
        }
        let moved = position - touch.start;
        match touch.gesture {
            Gesture::Tap { key } => {
                let action = self.layout.keys[key].action;
                let on_letter = matches!(action, Action::Char(c) if c.is_ascii_lowercase());
                if action == Action::Space {
                    if moved.x.abs() > SPACE_START * unit {
                        // A quick swipe changes language, a held one moves the cursor.
                        touch.gesture = if next != current && now - touch.since < LONG_PRESS {
                            Gesture::Language { key, next }
                        } else {
                            Gesture::Cursor { key, anchor: position.x }
                        };
                        self.haptic = true;
                    }
                } else if page == Page::Letters && on_letter && !private {
                    if moved.length() > GLIDE_START * unit && self.layout.key_at(point) != key {
                        touch.gesture = Gesture::Glide;
                        self.previewed = 0;
                        self.trail = None;
                    }
                } else {
                    let under = self.layout.key_at(point);
                    let movable = |a: Action| matches!(a, Action::Char(_));
                    if under != key && movable(action) && movable(self.layout.keys[under].action) {
                        touch.gesture = Gesture::Tap { key: under };
                        touch.since = now;
                    }
                }
            }
            Gesture::Popup { key, .. } => {
                let selected = self.popup_selection(key, moved.x);
                self.touches[index].gesture = Gesture::Popup { key, selected };
            }
            // Coming back gives up, and going to the other side is the other way.
            Gesture::Language { key, .. } => {
                let next = if moved.x.abs() > SPACE_START * unit { next } else { current };
                touch.gesture = Gesture::Language { key, next };
            }
            Gesture::Cursor { key, anchor } => {
                let steps = ((position.x - anchor) / (CURSOR_STEP * unit)).trunc();
                if steps != 0.0 {
                    let anchor = anchor + steps * CURSOR_STEP * unit;
                    touch.gesture = Gesture::Cursor { key, anchor };
                    self.editor.move_cursor(steps as i32);
                }
            }
            _ => {}
        }
    }

    fn finger_up(&mut self, touch: Touch, now: f64) {
        match touch.gesture {
            Gesture::Tap { key } => self.press_key(key, touch.start),
            Gesture::Glide => {
                self.editor.glide(&touch.trace);
                self.trail = Some((touch.trace, now));
            }
            Gesture::Popup { key, selected } => {
                let action = self.layout.keys[key].alternatives[selected];
                self.act(action, None);
            }
            Gesture::Language { next, .. } => {
                self.change_settings(Settings { language: next, ..self.settings.clone() });
            }
            Gesture::Suggestion { slot } if self.slot_at(touch.position) == Some(slot) => {
                let shown = self.shown_suggestions();
                if let Some(index) = shown[slot] {
                    self.haptic = true;
                    self.editor.choose(index);
                }
            }
            Gesture::SettingsButton if self.settings_button().contains(touch.position) => {
                self.act(Action::Settings, None);
            }
            _ => {}
        }
    }

    fn press_key(&mut self, key: usize, position: Pos2) {
        // The page may have changed since the finger went down.
        if let Some(key) = self.layout.keys.get(key) {
            self.act(key.action, Some(on_keys(position)));
        }
    }

    fn act(&mut self, action: Action, point: Option<Point>) {
        match action {
            Action::Show(page) => self.show_page(page),
            Action::Settings => {
                self.release_all();
                self.panel_open = true;
                self.dictionaries_open = false;
            }
            _ => {
                let on_letters = self.layout.page == Page::Letters;
                self.editor.press(action, point.filter(|_| on_letters));
                // A space after symbols means that they are over.
                if !on_letters && matches!(action, Action::Space | Action::Enter) {
                    self.show_page(Page::Letters);
                }
            }
        }
    }

    /// Deals with everything that depends on time alone.
    pub(crate) fn tick(&mut self, now: f64) {
        for index in 0..self.touches.len() {
            match self.touches[index].gesture {
                Gesture::Tap { key }
                    if now - self.touches[index].since >= LONG_PRESS
                        && !self.layout.keys[key].alternatives.is_empty() =>
                {
                    self.touches[index].gesture = Gesture::Popup { key, selected: 0 };
                    self.haptic = true;
                }
                Gesture::Repeat { key, next } if now >= next => {
                    self.editor.press(Action::Backspace, None);
                    self.haptic = true;
                    let next = now + REPEAT_INTERVAL;
                    self.touches[index].gesture = Gesture::Repeat { key, next };
                }
                Gesture::Glide => {
                    let trace = &self.touches[index].trace;
                    if trace.len() != self.previewed {
                        self.previewed = trace.len();
                        self.preview = self.editor.preview_glide(trace);
                    }
                }
                _ => {}
            }
        }
        if self.trail.as_ref().is_some_and(|(_, end)| now - end > TRAIL_FADE) {
            self.trail = None;
        }
    }

    /// When [`Self::tick`] has something to do if nothing else happens.
    pub(crate) fn next_event_in(&self, now: f64) -> Option<f64> {
        let fading = self.trail.is_some().then_some(0.0);
        let touches = self.touches.iter().filter_map(|touch| match touch.gesture {
            Gesture::Tap { key } if !self.layout.keys[key].alternatives.is_empty() => {
                Some(touch.since + LONG_PRESS - now)
            }
            Gesture::Repeat { next, .. } => Some(next - now),
            _ => None,
        });
        touches.chain(fading).reduce(f64::min).map(|delay| delay.max(0.0))
    }

    /// Suggestions from left to right: the one in use goes in the middle.
    pub(crate) fn shown_suggestions(&self) -> [Option<usize>; 3] {
        let count = self.editor.suggestions().len();
        [1, 0, 2].map(|index| (index < count).then_some(index))
    }

    fn slot_at(&self, position: Pos2) -> Option<usize> {
        let inside = (0.0..BAR).contains(&position.y) && position.x >= 0.0;
        inside.then(|| ((position.x / self.layout.size.x * 3.0) as usize).min(2))
    }

    pub(crate) fn settings_button(&self) -> Rect {
        Rect::from_min_size(Pos2::ZERO, Vec2::splat(BAR))
    }

    /// Where the alternatives of a key are drawn, the first one being right
    /// above the key and the others on the side that has room.
    pub(crate) fn popup_cells(&self, key: usize) -> Vec<Rect> {
        let key = &self.layout.keys[key];
        let size = vec2(self.layout.unit.min(48.0), key.rect.height() * 0.95);
        let center = key.rect.center().x;
        let count = key.alternatives.len() as f32;
        let to_the_right = center + (count - 0.5) * size.x <= self.layout.size.x;
        let step = if to_the_right { size.x } else { -size.x };
        let middle = BAR + key.rect.min.y - size.y / 2.0 - 4.0;
        let left = (center - size.x / 2.0).clamp(3.0, self.layout.size.x - size.x - 3.0);
        (0..key.alternatives.len())
            .map(|i| {
                let x = left + size.x / 2.0 + i as f32 * step;
                Rect::from_center_size(pos2(x, middle.max(size.y / 2.0 + 2.0)), size)
            })
            .collect()
    }

    fn popup_selection(&self, key: usize, moved: f32) -> usize {
        let cells = self.popup_cells(key);
        let target = cells[0].center().x + moved;
        let distance = |cell: &Rect| (cell.center().x - target).abs();
        (0..cells.len())
            .min_by(|&a, &b| distance(&cells[a]).total_cmp(&distance(&cells[b])))
            .unwrap_or(0)
    }

    /// The settings panel is made of ordinary egui widgets.
    fn touch_panel(&mut self, phase: Phase, pos: Pos2) {
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        self.panel_events.push(egui::Event::PointerMoved(pos));
        match phase {
            Phase::Down => self.panel_events.push(button(true)),
            Phase::Move => {}
            Phase::Up | Phase::Cancel => {
                self.panel_events.extend([button(false), egui::Event::PointerGone]);
            }
        }
    }
}

fn layout(settings: &Settings, page: Page, width: f32) -> Layout {
    Layout::new(settings.layout, page, width, settings.key_height).with_accents(settings.language)
}

/// From the whole keyboard to the area of the keys.
fn on_keys(position: Pos2) -> Point {
    Point::new(position.x, position.y - BAR)
}

#[cfg(test)]
mod tests {
    use keyboard_core::LayoutKind;

    use super::*;

    const WORDS: &str = "bonjour\t512\nmonde\t590\nle\t735\n";

    struct Bench {
        keyboard: Keyboard,
        now: f64,
    }

    impl Bench {
        fn new() -> Self {
            let mut keyboard = Keyboard::new(Dictionary::parse(WORDS), Settings::default());
            keyboard.start(FieldKind::Literal, Page::Letters, EnterIcon::NewLine, "", false);
            Self { keyboard, now: 0.0 }
        }

        fn center(&self, action: Action) -> Pos2 {
            let key = self.keyboard.layout.keys.iter().find(|k| k.action == action).unwrap();
            pos2(key.rect.center().x, key.rect.center().y + BAR)
        }

        fn touch(&mut self, id: u64, phase: Phase, position: Pos2) {
            self.now += 0.01;
            self.keyboard.touch(id, phase, position, self.now);
        }

        fn wait(&mut self, seconds: f64) {
            self.now += seconds;
            self.keyboard.tick(self.now);
        }

        fn tap(&mut self, action: Action) {
            let position = self.center(action);
            self.touch(0, Phase::Down, position);
            self.touch(0, Phase::Up, position);
        }

        /// Text written since the last call, ignoring what was composed.
        fn written(&mut self) -> String {
            let mut composed = String::new();
            let mut text = String::new();
            for edit in self.keyboard.take_edits() {
                match edit {
                    Edit::Compose(new) => composed = new,
                    Edit::Commit(new) => {
                        composed.clear();
                        text.push_str(&new);
                    }
                    Edit::Backspace => text.push('⌫'),
                    Edit::MoveCursor(by) => text.push_str(&format!("[{by}]")),
                    other => text.push_str(&format!("{other:?}")),
                }
            }
            text + &composed
        }
    }

    #[test]
    fn overlapping_taps_come_out_in_the_order_of_the_presses() {
        let mut bench = Bench::new();
        let (l, e) = (bench.center(Action::Char('l')), bench.center(Action::Char('e')));
        bench.touch(1, Phase::Down, l);
        bench.touch(2, Phase::Down, e);
        bench.touch(2, Phase::Up, e);
        bench.touch(1, Phase::Up, l);
        assert_eq!(bench.written(), "le");
    }

    #[test]
    fn gliding_over_keys_writes_a_word() {
        let mut bench = Bench::new();
        let stops: Vec<_> = "bonjour".chars().map(|c| bench.center(Action::Char(c))).collect();
        bench.touch(0, Phase::Down, stops[0]);
        for pair in stops.windows(2) {
            for i in 1..=8 {
                bench.touch(0, Phase::Move, pair[0].lerp(pair[1], i as f32 / 8.0));
                bench.wait(0.0);
            }
        }
        assert_eq!(bench.keyboard.preview.as_deref(), Some("bonjour"));
        // The preview never lags behind the finger, even by one point.
        bench.touch(0, Phase::Move, stops[6] + vec2(1.0, 0.0));
        bench.wait(0.0);
        assert_eq!(bench.keyboard.previewed, bench.keyboard.touches[0].trace.len());
        bench.touch(0, Phase::Up, *stops.last().unwrap());
        assert_eq!(bench.written(), "bonjour");
        assert_eq!(bench.keyboard.preview, None);
    }

    #[test]
    fn holding_a_key_offers_accents() {
        let mut bench = Bench::new();
        let e = bench.center(Action::Char('e'));
        bench.touch(0, Phase::Down, e);
        bench.wait(0.4);
        bench.touch(0, Phase::Up, e);
        assert_eq!(bench.written(), "é");

        bench.touch(0, Phase::Down, e);
        bench.wait(0.4);
        let next = e + vec2(bench.keyboard.layout.unit, 0.0);
        bench.touch(0, Phase::Move, next);
        bench.touch(0, Phase::Up, next);
        assert_eq!(bench.written(), "éè");
    }

    #[test]
    fn the_popup_stays_on_screen_and_opens_where_there_is_room() {
        let mut bench = Bench::new();
        for language in Language::ALL {
            for layout in [LayoutKind::Azerty, LayoutKind::Qwerty] {
                let settings = Settings { language, layout, ..Settings::default() };
                bench.keyboard.change_settings(settings);
                let layout = &bench.keyboard.layout;
                for key in 0..layout.keys.len() {
                    for cell in bench.keyboard.popup_cells(key) {
                        let inside = cell.min.x >= 0.0 && cell.max.x <= layout.size.x;
                        assert!(inside && cell.min.y >= 0.0, "{language:?} {key} {cell:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn holding_backspace_repeats() {
        let mut bench = Bench::new();
        let backspace = bench.center(Action::Backspace);
        bench.touch(0, Phase::Down, backspace);
        assert_eq!(bench.written(), "⌫");
        bench.wait(0.2);
        assert_eq!(bench.written(), "");
        for _ in 0..3 {
            bench.wait(0.4);
        }
        assert_eq!(bench.written(), "⌫⌫⌫");
        bench.touch(0, Phase::Up, backspace);
        bench.wait(1.0);
        assert_eq!(bench.written(), "");
    }

    #[test]
    fn sliding_on_the_space_bar_moves_the_cursor_and_writes_nothing() {
        let mut bench = Bench::new();
        let space = bench.center(Action::Space);
        let unit = bench.keyboard.layout.unit;
        bench.touch(0, Phase::Down, space);
        bench.touch(0, Phase::Move, space - vec2(0.8 * unit, 0.0));
        bench.touch(0, Phase::Move, space - vec2(1.45 * unit, 0.0));
        bench.touch(0, Phase::Up, space - vec2(1.45 * unit, 0.0));
        assert_eq!(bench.written(), "[-2]");
    }

    #[test]
    fn swiping_the_space_bar_goes_through_the_installed_languages() {
        let mut bench = Bench::new();
        bench.keyboard.set_installed(Language::English, true);
        bench.keyboard.set_installed(Language::Polish, true);
        let space = bench.center(Action::Space);
        let unit = bench.keyboard.layout.unit;
        let swipe = |bench: &mut Bench, hold: f64, stops: &[f32]| {
            bench.touch(0, Phase::Down, space);
            bench.wait(hold);
            for x in stops {
                bench.touch(0, Phase::Move, space + vec2(x * unit, 0.0));
            }
            bench.touch(0, Phase::Up, space + vec2(stops[stops.len() - 1] * unit, 0.0));
            bench.keyboard.settings().language
        };
        assert_eq!(swipe(&mut bench, 0.0, &[-1.0, -2.0]), Language::English);
        assert_eq!(swipe(&mut bench, 0.0, &[-2.0]), Language::Polish);
        assert_eq!(swipe(&mut bench, 0.0, &[-2.0]), Language::French);
        assert_eq!(swipe(&mut bench, 0.0, &[2.0]), Language::Polish);
        assert_eq!(swipe(&mut bench, 0.0, &[-2.0, 0.1]), Language::Polish);
        assert_eq!(bench.written(), "");
        // Holding first moves the cursor.
        assert_eq!(swipe(&mut bench, 0.4, &[-0.8, -1.45]), Language::Polish);
        assert_eq!(bench.written(), "[-2]");
        // Holding without moving is still a space.
        assert_eq!(swipe(&mut bench, 0.4, &[0.0]), Language::Polish);
        assert_eq!(bench.written(), " ");
    }

    #[test]
    fn a_cancelled_touch_writes_nothing() {
        let mut bench = Bench::new();
        let l = bench.center(Action::Char('l'));
        bench.touch(0, Phase::Down, l);
        bench.touch(0, Phase::Cancel, l);
        assert_eq!(bench.written(), "");
    }

    #[test]
    fn symbols_go_back_to_letters_after_a_space() {
        let mut bench = Bench::new();
        bench.tap(Action::Show(Page::Symbols));
        bench.tap(Action::Char('4'));
        bench.tap(Action::Char('2'));
        assert_eq!(bench.keyboard.layout.page, Page::Symbols);
        bench.tap(Action::Space);
        assert_eq!(bench.keyboard.layout.page, Page::Letters);
        assert_eq!(bench.written(), "42 ");
    }

    #[test]
    fn a_long_press_on_the_comma_opens_the_settings() {
        let mut bench = Bench::new();
        let comma = bench.center(Action::Char(','));
        bench.touch(0, Phase::Down, comma);
        bench.wait(0.4);
        bench.touch(0, Phase::Up, comma);
        assert!(bench.keyboard.panel_open);
        assert_eq!(bench.written(), "");
    }

    #[test]
    fn passwords_cannot_be_glided() {
        let mut bench = Bench::new();
        bench.keyboard.start(FieldKind::Private, Page::Letters, EnterIcon::Done, "", true);
        let (l, e) = (bench.center(Action::Char('l')), bench.center(Action::Char('e')));
        bench.touch(0, Phase::Down, l);
        for i in 1..=8 {
            bench.touch(0, Phase::Move, l.lerp(e, i as f32 / 8.0));
        }
        bench.touch(0, Phase::Up, e);
        assert_eq!(bench.written(), "e");
    }
}
