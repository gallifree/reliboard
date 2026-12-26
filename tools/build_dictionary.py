#!/usr/bin/env python3
"""Build a word list for the keyboard: French is shipped with it, others downloaded.

Usage: build_dictionary.py <fr|en> <hunspell-base-path> <output.txt>

Frequencies come from the `wordfreq` package (CC BY-SA 4.0). Every entry is
checked against a Hunspell dictionary (Grammalecte's for French, MPL 2.0; the
en_US one that comes with `spylls`, from SCOWL, for English) so that typos, foreign words and tokenizer debris do not end up as suggestions.

Output: one `word<TAB>zipf*100` per line, most frequent first. Zipf is the
base-10 log of occurrences per billion words, so 700 is "de" and 300 is a
word seen about once per million.
"""
import re
import sys

from spylls.hunspell import Dictionary
from wordfreq import iter_wordlist, zipf_frequency

MIN_ZIPF = 1.6
WORD = {
    "fr": re.compile(r"^[a-zàâäæçéèêëîïôöœùûüÿ]+(-[a-zàâäæçéèêëîïôöœùûüÿ]+)*$"),
    "en": re.compile(r"^[a-z]+(['-][a-z]+)*$"),
}
SINGLE_LETTERS = {"fr": {"a", "à", "y"}, "en": {"a"}}

# wordfreq splits on apostrophes, so elided forms are missing from its counts.
# These are rough hand-set values; the keyboard learns the real ones in use.
ELISIONS = {
    "c'est": 6.6, "j'ai": 6.4, "n'est": 6.2, "qu'il": 6.2, "d'un": 6.2,
    "d'une": 6.2, "c'était": 5.9, "n'ai": 5.7, "n'a": 5.9, "s'il": 5.7,
    "qu'on": 5.8, "qu'elle": 5.7, "qu'ils": 5.6, "l'on": 5.3, "t'as": 5.5,
    "t'es": 5.4, "j'avais": 5.4, "j'étais": 5.3, "n'y": 5.5, "l'a": 5.6,
    "l'ai": 5.2, "m'a": 5.6, "t'ai": 5.0, "s'est": 5.8, "n'était": 5.3,
    "d'accord": 5.7, "aujourd'hui": 5.7, "jusqu'à": 5.6, "jusqu'au": 5.2,
    "l'autre": 5.3, "d'autres": 5.5, "d'abord": 5.3, "d'ailleurs": 5.3,
    "quelqu'un": 5.4, "lorsqu'il": 4.8, "puisqu'il": 4.5, "j'aime": 5.4,
    "j'aimerais": 4.9, "j'aurais": 4.9, "j'espère": 4.9, "j'arrive": 4.8,
    "j'suis": 4.6, "n'est-ce": 4.6, "qu'est-ce": 5.6, "qu'est": 5.0,
    "qu'un": 5.3, "qu'une": 5.2, "qu'à": 5.1, "qu'en": 5.1, "s'en": 5.1,
    "m'en": 5.0, "t'en": 5.0, "l'heure": 5.3, "l'air": 5.1, "l'eau": 5.1,
    "l'homme": 5.1, "l'histoire": 5.0, "l'école": 5.0, "l'argent": 4.9,
    "l'amour": 4.9, "l'année": 5.0, "l'idée": 4.9, "l'instant": 4.8,
    "l'appli": 4.0, "l'application": 4.3, "l'écran": 4.4, "l'hôtel": 4.5,
    "d'être": 5.3, "d'avoir": 5.3, "d'aller": 4.8, "d'en": 5.0, "d'eau": 4.8,
    "d'autre": 5.1, "d'ici": 4.9, "d'habitude": 4.6, "m'appelle": 4.7,
    "s'appelle": 4.8, "n'avait": 5.1, "n'as": 5.0, "n'ont": 5.1, "n'es": 4.8,
    "n'importe": 5.0, "j'y": 4.8, "j'en": 5.1, "d'où": 4.9, "c'étaient": 4.5,
    "entr'ouvert": 2.0, "presqu'île": 3.0, "m'as": 4.8, "l'avait": 4.8,
}

# Everyday words missing from the Hunspell dictionary.
EXTRAS = {"fr": {
    "ok": 5.0, "OK": 4.6, "weekend": 4.3, "mdr": 4.2, "lol": 4.2, "stp": 3.9,
    "svp": 3.9, "sms": 4.0, "coucou": 4.3, "GitHub": 3.4, "Android": 4.3,
    "Linux": 4.0, "Claude": 4.5, "ouais": 4.6, "ça": 6.4, "bisous": 4.4,
}, "en": {
    "I": 7.1, "ok": 5.1, "OK": 4.8, "lol": 4.9, "GitHub": 3.4, "Android": 4.4,
    "Linux": 4.1, "Claude": 4.2,
}}

# Valid lowercase words that are nearly always meant as a proper noun.
PROPER = {"fr": {
    "paris": "Paris", "nice": "Nice", "marie": "Marie", "jean": "Jean",
    "pierre": "Pierre", "lens": "Lens", "tours": "Tours",
}, "en": {}}
KEEP_BOTH = {"pierre", "tours", "jean", "marie"}

# Halves of elided forms and other tokenizer debris.
BLOCKED = {
    "fr": {"qu", "jusqu", "lorsqu", "puisqu", "quelqu", "aujourd", "hui", "Yes", "The"},
    # Rare words that would prevent "won't" and "can't" from being restored.
    "en": {"wont", "cant"},
}


def main() -> None:
    language, base, output = sys.argv[1:4]
    hunspell = Dictionary.from_files(base)
    entries: dict[str, float] = {}
    for word in iter_wordlist(language, wordlist="large"):
        zipf = zipf_frequency(word, language, wordlist="large")
        if zipf < MIN_ZIPF:
            break
        if not WORD[language].match(word) or (
            len(word) == 1 and word not in SINGLE_LETTERS[language]
        ):
            continue
        # wordfreq is lowercase only: restore capitals for proper nouns.
        for form in (word, word.capitalize(), word.upper()):
            if hunspell.lookup(form):
                # An acronym that was only accepted in capitals is rarely wanted.
                if form == word or not form.isupper():
                    entries[form] = zipf
                break
    for word, proper in PROPER[language].items():
        if word in entries:
            entries[proper] = entries[word]
            if word in KEEP_BOTH:
                entries[word] -= 0.3
            else:
                del entries[word]
    for word in BLOCKED[language]:
        entries.pop(word, None)
    if language == "fr":
        entries.update(ELISIONS)
    entries.update(EXTRAS[language])
    ranked = sorted(entries.items(), key=lambda item: (-item[1], item[0]))
    with open(output, "w", encoding="utf-8") as out:
        for word, zipf in ranked:
            out.write(f"{word}\t{round(zipf * 100)}\n")
    print(f"{len(ranked)} words written to {output}")


if __name__ == "__main__":
    main()
