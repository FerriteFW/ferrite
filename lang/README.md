# Ferrite in other languages

**Everything here is a draft.** No native speaker has checked any of it, and no release carries a language yet.

The firmware stays English. A language pack in the radio's flash holds translations, and the radio looks each text up as it draws it. A text that isn't in the pack, or has no room, stays English.

## What is where

| Path | What |
| --- | --- |
| `fr.po`, `pl.po` | The translations: French and Polish, about 140 texts each of about 3,100 |
| `words/glossary.csv` | The radio terms and what each means here. Read it first |
| `words/strings.csv` | The screen texts with their context, and the room each has where it is known |
| `terms/*.csv` | The glossary's terms in six languages, with sources |
| `terms/*.md` | Notes per language: style, traps, what to check first |
| `letters.bin` | The accented letters as pixels, drawn from the UI's own font |

In the term files, `sourced` means a manual or a club's page uses the word, `english` means hams there use the English one, and `guess` means nobody has confirmed it.

## Changing a translation

Edit the `.po` file (any .po editor will do), then:

```
python3 tools/lang.py check fr                 # placeholders, letters, texts too wide or gone
python3 tools/lang.py check fr --missing       # and what is still English
python3 tools/lang.py merge fr --all           # target/lang/fr.po: every text, to fill in
python3 tools/lang.py packs target/lang/packs --build ID   # the packs, for tools/ffw.py --languages
```

- Keep every `{}`: a number or a name goes there.
- `msgctxt "hint"` is the short form for the hint bar; `"screen:NAME"` is the meaning on one screen.
- `#, fuzzy` marks a draft. Remove it once a native speaker agrees.
- `python3 tools/lang.py pack pseudo OUT.bin` makes a stand-in language: accents, and a quarter longer. A text still in plain English on the screen can't be translated yet.

## Sources

Translations are our own, or a contributor's. Don't copy texts from another firmware, or from anything whose licence doesn't allow it. A manual can show which word hams use; its sentences stay in it.

## Open questions

The numbers are the ones the term notes use.

1. Weather alert names, ACARS labels, FM programme types, DSC categories: translate, or keep the standard's English? ACARS labels are English for now.
2. The APRS Mic-E status names (Off duty, En route): keep English, as other radios do?
3. Quick messages go on the air as they are shown. English for now.
4. The default zone and range names are stored in the radio: translate them at first start, or never?
5. The SSTV test card goes on the air: keep?
6. The status bar's marks (SCN, DRY, LOW) and N, E, S, W: the same in every language?

The word list leaves out the texts only the RM-08 shows.
