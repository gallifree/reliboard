//! Checks on the real dictionaries: what their users expect to just work.

use keyboard_core::{Action, Dictionary, Edit, Editor, FieldKind, Layout, LayoutKind, Page};

fn type_text(input: &str) -> String {
    type_with(include_str!("../../../assets/fr.txt"), LayoutKind::Azerty, input)
}

fn type_with(dictionary: &str, layout: LayoutKind, input: &str) -> String {
    let layout = Layout::new(layout, Page::Letters, 400.0, 54.0);
    let dictionary = Dictionary::parse(dictionary);
    let mut editor = Editor::new(dictionary, &layout);
    editor.start(FieldKind::Text, "", true);
    let (mut text, mut composed) = (String::new(), String::new());
    for c in input.chars() {
        let action = if c == ' ' { Action::Space } else { Action::Char(c) };
        let key = layout.keys.iter().find(|k| k.action == action);
        editor.press(action, key.map(|k| k.rect.center()));
        for edit in editor.take_edits() {
            match edit {
                Edit::Compose(new) => composed = new,
                Edit::Commit(new) => {
                    composed.clear();
                    text.push_str(&new);
                }
                other => panic!("unexpected {other:?}"),
            }
        }
    }
    text + &composed
}

#[test]
fn lazy_typing_gives_proper_french() {
    let cases = [
        ("jai ete tres content ", "J'ai été très content "),
        ("cest a cote de lecole ", "C'est a cote de l'école "),
        ("on va etre en retard ", "On va être en retard "),
        ("ca marche bien, merci ", "Ça marche bien, merci "),
        ("aujourdhui il fait beau ", "Aujourd'hui il fait beau "),
        ("je ne sais pas encore ", "Je ne sais pas encore "),
        ("quelquun a appele ", "Quelqu'un a appelé "),
        ("rendez-vous a paris ", "Rendez-vous a Paris "),
    ];
    for (typed, expected) in cases {
        assert_eq!(type_text(typed), expected);
    }
}

#[test]
fn common_typos_are_fixed() {
    let cases = [
        ("bonjiur ", "Bonjour "),
        ("demian ", "Demain "),
        ("telepohne ", "Téléphone "),
        ("pourqoi ", "Pourquoi "),
        ("mainteant ", "Maintenant "),
        ("probleme ", "Problème "),
    ];
    for (typed, expected) in cases {
        assert_eq!(type_text(typed), expected);
    }
}

#[test]
fn lazy_typing_gives_proper_english() {
    let cases = [
        ("i dont know ", "I don't know "),
        ("yes i think its fine ", "Yes I think its fine "),
        ("im in london on monday ", "I'm in London on Monday "),
        ("we wont go, sorry ", "We won't go, sorry "),
        ("i cant beleive it ", "I can't believe it "),
    ];
    for (input, expected) in cases {
        let english = include_str!("../../../dictionaries/en.txt");
        assert_eq!(type_with(english, LayoutKind::Qwerty, input), expected);
    }
}
