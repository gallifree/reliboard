#!/usr/bin/env python3
"""Convert HeliBoard's word lists into dictionaries for the keyboard.

Usage: import_heliboard.py <folder-of-combined-files> <output-folder>

The word lists are `wordlists/main_<name>.combined` in
https://codeberg.org/Helium314/aosp-dictionaries. Only those whose license is
known and allows sharing changed versions are listed here, minus those that do
not tell common words from rare ones (Bosnian, Latin, Mirandese).

Their frequencies are on scales that differ from one list to the next, so only
the order of the words is kept: by Zipf's law, a frequency follows from a rank.

Output: one `word<TAB>zipf*100` per line, like `build_dictionary.py`, and a
`SOURCES.md` with the origin and license of each file.
"""
import math
import re
import sys
import unicodedata
from pathlib import Path

ANDROID = "Android Open Source Project, Apache 2.0"
LEIPZIG = "Leipzig Corpora Collection, CC BY 4.0"
LISTS = {
    "af": ("af__experimental", LEIPZIG),
    "ca": ("ca__experimental", LEIPZIG),
    "ceb": ("ceb__experimental", LEIPZIG),
    "cs": ("cs", ANDROID),
    "da": ("da", ANDROID),
    "de": ("de__legacy", ANDROID),
    "de_CH": ("de_CH", ANDROID + ", with words from openthesaurus.de, CC BY-SA 4.0"),
    "en_GB": ("en_GB", ANDROID),
    "eo": ("eo__experimental", LEIPZIG),
    "es": ("es", ANDROID),
    "et": ("et__experimental", LEIPZIG),
    "eu": ("eu", "AnySoftKeyboard, Apache 2.0"),
    "fi": ("fi", ANDROID),
    "ga": ("ga", "https://codeberg.org/goibhniu/aosp-gaeilge, CC BY 4.0"),
    "gl": ("gl__experimental", LEIPZIG),
    "hr": ("hr", ANDROID),
    "hu": ("hu__experimental", LEIPZIG),
    "id": ("id__experimental", LEIPZIG),
    "is": ("is__experimental", LEIPZIG),
    "it": ("it", ANDROID),
    "lt": ("lt", ANDROID),
    "lv": ("lv", ANDROID),
    "mg": ("mg", LEIPZIG),
    "nb": ("nb", ANDROID),
    "nl": ("nl", ANDROID),
    "nn": ("nn", "Wikipedia, CC BY-SA 4.0"),
    "pl": ("pl", ANDROID),
    "pt_BR": ("pt_BR", ANDROID),
    "pt_PT": ("pt_PT", ANDROID),
    "ro": ("ro", ANDROID),
    "sk": ("sk__experimental", "https://github.com/hermitdave/FrequencyWords, CC BY 4.0"),
    "sl": ("sl", ANDROID),
    "sr": ("sr_ZZ", ANDROID),
    "sv": ("sv", ANDROID),
    "tl": ("tl__experimental", LEIPZIG),
    "tok": ("tok", "jan Talya, from ilo Linku, CC BY-SA 4.0"),
    "tr": ("tr__legacy", ANDROID),
}
MAX_WORDS = 100_000
ENTRY = re.compile(r"^\s*word=([^,]+),\s*f=+(\d+)(.*)")
# The letters known to `keys_of` in crates/core/src/dictionary.rs.
LETTERS = (
    "a-zàâäáãåāăąçćĉċčďđðéèêëēĕėęěĝğġģĥħîïíìĩīĭįıĵķĺļľłñńņňôöóòõøōŏő"
    "ŕřśŝşšșţťțùûüúũūŭůűųŵÿýŷȳźżžœæßþ"
)
WORD = re.compile(rf"[{LETTERS}]+(['·-][{LETTERS}]+)*")


def lower(word: str) -> str:
    return word.replace("İ", "i").lower()


def convert(lines, language: str) -> list[tuple[str, int]]:
    frequencies: dict[str, int] = {}
    for line in lines:
        entry = ENTRY.match(line)
        if not entry or "not_a_word=true" in entry[3]:
            continue
        word = unicodedata.normalize("NFC", entry[1].strip().replace("’", "'"))
        if language == "ro":
            word = word.translate(str.maketrans("şţŞŢ", "șțȘȚ"))
        if WORD.fullmatch(lower(word)):
            frequencies[word] = max(int(entry[2]), frequencies.get(word, 0))

    def wanted(word: str, frequency: int) -> bool:
        # A capital that only comes from the start of sentences.
        if language not in ("de", "de_CH") and word != lower(word):
            return frequency > frequencies.get(lower(word), -1)
        return True

    ranked = sorted(
        ((word, f) for word, f in frequencies.items() if wanted(word, f)),
        # Words that are as frequent as each other stay in the order of the file,
        # often a finer one.
        key=lambda item: -item[1],
    )
    # Letters alone are mostly debris, unless they are very common words.
    return [
        (word, round(780 - 100 * math.log10(rank)))
        for rank, (word, _) in enumerate(ranked[:MAX_WORDS], start=1)
        if len(word) > 1 or rank <= 100
    ]


def main() -> None:
    source, output = map(Path, sys.argv[1:3])
    rows = []
    for language, (name, origin) in sorted(LISTS.items()):
        with open(source / f"{name}.combined", encoding="utf-8") as lines:
            words = convert(lines, language)
        assert len(words) > 100, f"{language}: only {len(words)} words"
        text = "".join(f"{word}\t{zipf}\n" for word, zipf in words)
        (output / f"{language}.txt").write_text(text, encoding="utf-8")
        rows.append(f"| `{language}.txt` | {len(words)} | `main_{name}` | {origin} |\n")
        print(f"{language}: {len(words)} words")
    (output / "SOURCES.md").write_text(
        "# Where the dictionaries come from\n\n"
        "`en.txt` is made by `tools/build_dictionary.py`: frequencies from wordfreq\n"
        "(CC BY-SA 4.0), spelling from SCOWL.\n\n"
        "The others are made by `tools/import_heliboard.py` from the word lists gathered by\n"
        "HeliBoard in <https://codeberg.org/Helium314/aosp-dictionaries>. They were changed:\n"
        "words sorted out, frequencies recomputed. Each one keeps the license of its origin.\n"
        "Licenses: [Apache 2.0](LICENSE-Apache-2.0.txt),\n"
        "[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/),\n"
        "[CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/).\n\n"
        "| File | Words | HeliBoard list | Origin and license |\n| --- | --- | --- | --- |\n"
        + "".join(rows),
        encoding="utf-8",
    )


def test() -> None:
    lines = ["dictionary=main:x", " word=La,f=9", " word=la,f=10", "  bigram=de,f=1",
             " word=Rome,f=8", "word=x1,f=7", " word=ok, f=0", " word=co’è,f=5,not_a_word=true"]
    lines += [f" word=mot{chr(97 + i // 26)}{chr(97 + i % 26)},f=3" for i in range(200)]
    words = convert(lines, "xx")
    assert [w for w, _ in words[:2]] == ["la", "Rome"] and len(words) == 203, words[:5]
    assert words[0] == ("la", 780) and words[-1][0] == "ok"


if __name__ == "__main__":
    test()
    main()
