//! Everything the keyboard knows, without any Android or graphics dependency.
//!
//! * [`layout`]: where the keys are and what they do.
//! * [`dictionary`]: words, frequencies and what was learned from the user.
//! * [`language`]: the languages that have a dictionary.
//! * [`glide`]: turns a finger trace into words.
//! * [`tap`]: completes and corrects tapped words.
//! * [`editor`]: turns key presses into text edits for the host application.

pub mod dictionary;
pub mod editor;
pub mod geometry;
pub mod glide;
pub mod language;
pub mod layout;
pub mod settings;
pub mod tap;

pub use dictionary::Dictionary;
pub use editor::{Edit, Editor, FieldKind};
pub use geometry::{Point, Rect};
pub use language::Language;
pub use layout::{Action, Key, Layout, LayoutKind, Page};
pub use settings::{Settings, Theme};
