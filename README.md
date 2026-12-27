# Reliboard

An Android keyboard in Rust and egui: tap and glide typing in French,
and in 38 other languages to download. It works offline, and only goes online to download a dictionary.

It aims at the comfort of HeliBoard and KeliBoard with far fewer settings: five
of them, right in the keyboard. Glide typing needs no proprietary library: the
decoder is part of this repository.

## Status

Everything but the last step has been tested on a PC: the logic, the drawing,
the web version, and the JNI bridge in a desktop JVM. The Kotlin code was
type-checked against the public Android API. The application runs on
a phone, where it has only been tried briefly.

Not there yet: next-word prediction, emoji, alphabets other than Latin, clipboard history,
swiping on backspace to delete words, TalkBack, keyboard split for landscape.

## Layout

| Path | Contents |
| --- | --- |
| `crates/core` | Layouts, dictionary, glide decoder, tap correction, editing. No dependency. |
| `crates/ui` | Touches, drawing and settings panel with egui; OpenGL ES through EGL. |
| `crates/android` | JNI bridge, built as `libreliboard.so`. |
| `crates/web` | The same keyboard in a web page. |
| `android` | The input method service in Kotlin, as thin as possible. |
| `assets` | French dictionary and font. |
| `dictionaries` | The other dictionaries, downloaded from the settings. |
| `tools` | Script that builds the dictionaries. |

An input method has to be a Kotlin or Java `InputMethodService`. It lends the
surface of its view to Rust, forwards touches, and applies the edits it gets
back. Everything runs on the main thread, and nothing is drawn without a reason.

## Building

With the Android SDK, an NDK and Rust:

```sh
cd android
./gradlew installDebug   # runs ../build-native.sh for the Rust part
```

Then open Reliboard on the phone and follow its two steps. GitHub Actions builds
the APK as well: see the artifacts of each run.

Without a phone:

```sh
cargo test --workspace
cargo run --release -p keyboard-core --example glide_bench
EGL_PLATFORM=surfaceless cargo run -p keyboard-ui --example screenshot -- screenshots
./build-web.sh && python3 -m http.server --directory crates/web/www
```

## Dictionaries

French is built in. The others are files of the `dictionaries-1` release:

```sh
gh release create dictionaries-1 dictionaries/*.txt dictionaries/SOURCES.md --title Dictionaries
```

English is built by `tools/build_dictionary.py`. The others are converted by
`tools/import_heliboard.py` from HeliBoard's word lists, and are only kept in the
release. [`SOURCES.md`](dictionaries/SOURCES.md) gives the origin and license of each.

To add one, put it in that release and add its language to
`crates/core/src/language.rs`.

Swiping the space bar goes from one installed language to the next. Holding it
before sliding moves the cursor, as sliding alone does with a single language.

## How gliding works

Each word has an ideal path, the line that joins its keys. For a given trace, the
decoder keeps the words that start, end and measure about the same, compares both
curves point by point, checks that the finger went by each letter in order, then
weighs in how common the word is (see `crates/core/src/glide.rs`).

`glide_bench` measures it on simulated traces: the right word comes first about
93 % of the time on AZERTY and is among the first three 99 % of the time, in half
a millisecond on a PC. Real fingers will do worse: the weights at the top of
`glide.rs` should be tuned on real traces.

## Privacy

The words you use are kept in the private storage of the application, to suggest
them more often. Password fields and private browsing are left out.

The network permission serves one purpose: downloading a dictionary from the
releases of this repository, when you ask for it in the settings. Nothing is ever
sent, but GitHub sees your IP address, as for any download.

## Credits

- Word frequencies: [wordfreq](https://github.com/rspeer/wordfreq) by Robyn
  Speer, data under CC BY-SA 4.0. `assets/fr.txt` and `dictionaries/en.txt`
  derive from it and stay under that license.
- Other languages: the [word lists of HeliBoard](https://codeberg.org/Helium314/aosp-dictionaries),
  from the Android Open Source Project, the Leipzig Corpora Collection and others.
- Spelling: Grammalecte's Hunspell dictionary, MPL 2.0, and the en_US one from
  [SCOWL](http://wordlist.aspell.net/), used as filters.
- Font: [Inter](https://rsms.me/inter/), SIL Open Font License 1.1, reduced to
  the characters in use. See `assets/Inter-LICENSE.txt`.

No license was chosen for the code yet.
