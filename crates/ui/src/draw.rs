//! Painting. Nothing here changes the state of the keyboard.

use egui::{
    Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Ui,
    Vec2, pos2, vec2,
};
use keyboard_core::editor::Shift;
use keyboard_core::{Action, Page, Point};

use crate::keyboard::{BAR, EnterIcon, Gesture, Keyboard, TRAIL_FADE};
use crate::panel;
use crate::theme::Palette;

const GAP: Vec2 = vec2(2.5, 4.0);
const ROUNDING: CornerRadius = CornerRadius::same(8);

impl Keyboard {
    pub(crate) fn show(&mut self, ui: &mut Ui, palette: &Palette, now: f64) {
        if self.panel_open {
            panel::show(self, ui, palette);
            return;
        }
        let painter = ui.painter().clone();
        self.draw_bar(&painter, palette);
        for index in 0..self.layout.keys.len() {
            self.draw_key(&painter, palette, index);
        }
        self.draw_trails(&painter, palette, now);
        for touch in &self.touches {
            match touch.gesture {
                Gesture::Tap { key } => self.draw_bubble(&painter, palette, key),
                Gesture::Popup { key, selected } => {
                    self.draw_popup(&painter, palette, key, selected);
                }
                _ => {}
            }
        }
    }

    fn draw_bar(&self, painter: &Painter, palette: &Palette) {
        let width = self.layout.size.x;
        if let Some(word) = &self.preview {
            let center = pos2(width / 2.0, BAR / 2.0);
            text(painter, center, word, 18.0, palette.accent, width - 16.0);
            return;
        }
        let suggestions = self.editor.suggestions();
        if suggestions.is_empty() {
            let pressed = self.touches.iter().any(|t| t.gesture == Gesture::SettingsButton);
            let color = if pressed { palette.accent } else { palette.faint };
            gear(painter, self.settings_button().center(), 9.0, color);
            return;
        }
        let third = width / 3.0;
        for (slot, index) in self.shown_suggestions().into_iter().enumerate() {
            let area = Rect::from_min_size(pos2(slot as f32 * third, 0.0), vec2(third, BAR));
            if let Some(index) = index {
                if self.touches.iter().any(|t| t.gesture == Gesture::Suggestion { slot }) {
                    painter.rect_filled(area.shrink2(vec2(3.0, 5.0)), ROUNDING, palette.pressed);
                }
                let suggestion = &suggestions[index];
                let color = if suggestion.selected { palette.accent } else { palette.text };
                text(painter, area.center(), &suggestion.text, 17.0, color, third - 14.0);
            }
            if slot > 0 {
                let ends = area.min.y + 13.0..=area.max.y - 13.0;
                painter.vline(area.min.x, ends, Stroke::new(1.0, palette.special));
            }
        }
    }

    fn key_area(&self, index: usize) -> Rect {
        let rect = self.layout.keys[index].rect;
        Rect::from_min_max(pos2(rect.min.x, rect.min.y + BAR), pos2(rect.max.x, rect.max.y + BAR))
            .shrink2(GAP)
    }

    fn draw_key(&self, painter: &Painter, palette: &Palette, index: usize) {
        let key = &self.layout.keys[index];
        let area = self.key_area(index);
        let pressed = self.touches.iter().any(|touch| match touch.gesture {
            Gesture::Tap { key }
            | Gesture::Repeat { key, .. }
            | Gesture::Popup { key, .. }
            | Gesture::Language { key, .. }
            | Gesture::Cursor { key, .. } => key == index,
            _ => false,
        });
        let (fill, color) = match key.action {
            _ if pressed => (palette.pressed, palette.text),
            Action::Enter => (palette.accent, palette.on_accent),
            Action::Char(_) | Action::Space => (palette.key, palette.text),
            _ => (palette.special, palette.text),
        };
        painter.rect_filled(area, ROUNDING, fill);

        let center = area.center();
        match key.action {
            Action::Char(c) => {
                let size = if self.layout.page == Page::Letters { 22.0 } else { 20.0 };
                text(painter, center, &self.label(c), size, color, area.width());
            }
            Action::Space => {
                let swiped = self.touches.iter().find_map(|touch| match touch.gesture {
                    Gesture::Language { next, .. } => Some(next),
                    _ => None,
                });
                let current = self.settings().language;
                let language = swiped.unwrap_or(current).name();
                let mut name = match self.settings().layout {
                    keyboard_core::LayoutKind::Azerty => language.to_owned(),
                    keyboard_core::LayoutKind::Qwerty => format!("{language} · QWERTY"),
                };
                if self.neighbour(true) != current {
                    name = format!("‹  {name}  ›");
                }
                let color = if swiped.is_some() { palette.text } else { palette.faint };
                text(painter, center, &name, 12.5, color, area.width());
            }
            Action::Show(page) => {
                let name = match page {
                    Page::Letters => "ABC",
                    Page::Symbols => "?123",
                    Page::MoreSymbols => "=\\<",
                };
                text(painter, center, name, 14.0, color, area.width());
            }
            Action::Shift => shift(painter, center, self.editor.shift(), palette),
            Action::Backspace => backspace(painter, center, color),
            Action::Enter => enter(painter, center, self.enter, color),
            Action::Settings => gear(painter, center, 9.0, color),
        }

        // What a long press gives.
        match key.alternatives.first() {
            Some(Action::Char(c)) if self.layout.page == Page::Letters => {
                let corner = area.right_top() + vec2(-4.0, 2.5);
                let font = FontId::proportional(10.5);
                painter.text(corner, Align2::RIGHT_TOP, self.label(*c), font, palette.faint);
            }
            Some(Action::Settings) => {
                gear(painter, area.right_top() + vec2(-8.0, 8.0), 3.6, palette.faint);
            }
            _ => {}
        }
    }

    fn label(&self, c: char) -> String {
        let upper = c.to_uppercase();
        if self.editor.shift() == Shift::Off || upper.clone().count() > 1 {
            c.to_string()
        } else {
            upper.to_string()
        }
    }

    /// The finger hides the key: the letter is shown above it.
    fn draw_bubble(&self, painter: &Painter, palette: &Palette, index: usize) {
        let Action::Char(c) = self.layout.keys[index].action else { return };
        let area = self.key_area(index);
        let size = vec2(area.width() + 8.0, area.height());
        let half = size.x / 2.0;
        let x = area.center().x.clamp(half + 2.0, self.layout.size.x - half - 2.0);
        let y = (area.min.y - size.y / 2.0 - 5.0).max(size.y / 2.0 + 1.0);
        let bubble = Rect::from_center_size(pos2(x, y), size);
        painter.rect_filled(bubble, CornerRadius::same(10), palette.accent);
        text(painter, bubble.center(), &self.label(c), 26.0, palette.on_accent, size.x);
    }

    fn draw_popup(&self, painter: &Painter, palette: &Palette, key: usize, selected: usize) {
        let cells = self.popup_cells(key);
        let frame = cells.iter().fold(cells[0], |all, cell| all.union(*cell)).expand(2.0);
        let radius = CornerRadius::same(10);
        painter.rect_filled(frame, radius, palette.special);
        let border = Stroke::new(1.0, palette.pressed);
        painter.rect_stroke(frame, radius, border, StrokeKind::Outside);
        for (index, cell) in cells.iter().enumerate() {
            let color = if index == selected {
                painter.rect_filled(*cell, ROUNDING, palette.accent);
                palette.on_accent
            } else {
                palette.text
            };
            match self.layout.keys[key].alternatives[index] {
                Action::Char(c) => {
                    text(painter, cell.center(), &self.label(c), 23.0, color, cell.width());
                }
                _ => gear(painter, cell.center(), 9.0, color),
            }
        }
    }

    fn draw_trails(&self, painter: &Painter, palette: &Palette, now: f64) {
        for touch in &self.touches {
            if touch.gesture == Gesture::Glide {
                draw_trail(painter, &touch.trace, palette.accent, 1.0);
            }
        }
        if let Some((trace, end)) = &self.trail {
            let left = 1.0 - ((now - end) / TRAIL_FADE) as f32;
            draw_trail(painter, trace, palette.accent, left.clamp(0.0, 1.0));
        }
    }
}

/// The end of a trace, getting thinner away from the finger. `size` goes from 1
/// to 0 as it disappears: shrinking hides the overlaps that fading would show.
fn draw_trail(painter: &Painter, trace: &[Point], color: Color32, size: f32) {
    const LENGTH: f32 = 260.0;
    const WIDTH: f32 = 7.0;
    let mut walked = 0.0;
    for pair in trace.windows(2).rev() {
        let left = 1.0 - walked / LENGTH;
        if left <= 0.0 {
            break;
        }
        let [a, b] = [pair[0], pair[1]].map(|p| pos2(p.x, p.y + BAR));
        let width = WIDTH * size * left.sqrt();
        painter.line_segment([a, b], Stroke::new(width, color));
        // Round joints: segments alone leave notches in the curves.
        painter.circle_filled(b, width / 2.0, color);
        walked += a.distance(b);
    }
}

/// Centered text, made smaller if it does not fit.
fn text(painter: &Painter, center: Pos2, text: &str, size: f32, color: Color32, width: f32) {
    let layout = |size| painter.layout_no_wrap(text.to_owned(), FontId::proportional(size), color);
    let mut galley = layout(size);
    if galley.size().x > width {
        galley = layout((size * width / galley.size().x).max(9.0));
    }
    painter.galley(center - galley.size() / 2.0, galley, color);
}

fn shift(painter: &Painter, center: Pos2, state: Shift, palette: &Palette) {
    let points: Vec<_> =
        [(0.0, -8.5), (8.5, 0.5), (4.0, 0.5), (4.0, 6.5), (-4.0, 6.5), (-4.0, 0.5), (-8.5, 0.5)]
            .map(|(x, y)| center + vec2(x, y))
            .to_vec();
    let color = if state == Shift::Off { palette.text } else { palette.accent };
    if state != Shift::Off {
        // Painter only fills convex shapes: the head, then the shaft.
        painter.add(Shape::convex_polygon(
            vec![points[0], points[1], points[6]],
            color,
            Stroke::NONE,
        ));
        // They overlap a little, or a seam would show between them.
        painter.rect_filled(
            Rect::from_two_pos(points[2] - vec2(0.0, 1.0), points[4]),
            CornerRadius::ZERO,
            color,
        );
    }
    painter.add(Shape::closed_line(points, Stroke::new(1.7, color)));
    if state == Shift::Locked {
        let y = center.y + 10.0;
        painter.hline(center.x - 5.0..=center.x + 5.0, y, Stroke::new(2.0, color));
    }
}

fn backspace(painter: &Painter, center: Pos2, color: Color32) {
    let stroke = Stroke::new(1.7, color);
    let outline = [(-10.5, 0.0), (-4.5, -7.0), (9.5, -7.0), (9.5, 7.0), (-4.5, 7.0)];
    painter.add(Shape::closed_line(outline.map(|(x, y)| center + vec2(x, y)).to_vec(), stroke));
    let cross = center + vec2(2.0, 0.0);
    for side in [-1.0, 1.0] {
        let arm = vec2(3.0, 3.0 * side);
        painter.line_segment([cross - arm, cross + arm], stroke);
    }
}

fn enter(painter: &Painter, center: Pos2, icon: EnterIcon, color: Color32) {
    let stroke = Stroke::new(2.0, color);
    let line = |points: &[(f32, f32)]| {
        painter
            .add(Shape::line(points.iter().map(|&(x, y)| center + vec2(x, y)).collect(), stroke));
    };
    match icon {
        EnterIcon::NewLine => {
            line(&[(8.0, -6.0), (8.0, 2.0), (-8.0, 2.0)]);
            line(&[(-3.5, -2.5), (-8.0, 2.0), (-3.5, 6.5)]);
        }
        EnterIcon::Search => {
            painter.circle_stroke(center + vec2(-1.5, -1.5), 5.5, stroke);
            line(&[(2.6, 2.6), (7.5, 7.5)]);
        }
        EnterIcon::Send => {
            line(&[(-8.0, -7.0), (8.5, 0.0), (-8.0, 7.0), (-5.0, 0.0), (-8.0, -7.0)]);
            line(&[(-5.0, 0.0), (1.0, 0.0)]);
        }
        EnterIcon::Next => {
            line(&[(-8.0, 0.0), (8.0, 0.0)]);
            line(&[(2.5, -5.5), (8.0, 0.0), (2.5, 5.5)]);
        }
        EnterIcon::Done => line(&[(-7.5, 0.5), (-2.5, 5.5), (7.5, -5.5)]),
    }
}

fn gear(painter: &Painter, center: Pos2, radius: f32, color: Color32) {
    const TEETH: usize = 8;
    let stroke = Stroke::new(radius * 0.3, color);
    painter.circle_stroke(center, radius * 0.62, stroke);
    for tooth in 0..TEETH {
        let angle = std::f32::consts::TAU * tooth as f32 / TEETH as f32;
        let direction = Vec2::angled(angle);
        let ends = [center + direction * radius * 0.7, center + direction * radius];
        painter.line_segment(ends, Stroke::new(radius * 0.36, color));
    }
}
