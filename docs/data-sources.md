# Data sources

`tools/fetch-sources.sh` downloads all of them to `~/.cache/fdict/sources`. `--refresh` fetches them again.

| Source | Used for | Version | Licence |
| --- | --- | --- | --- |
| [Wiktionary](https://en.wiktionary.org), as extracted by [wiktextract](https://github.com/tatuylonen/wiktextract) and published at [kaikki.org](https://kaikki.org/dictionary/English/) | Definitions, examples, links, IPA, etymology, synonyms, related words | 30 October 2026, 1,497,827 entries used | CC BY-SA 4.0 and GFDL |
| Wiktionary's entries for [Latin, German, Dutch, French, Old English and Old Norse](https://kaikki.org/dictionary/), from the same place | Explaining the foreign words in etymologies. They are not headwords | 30 October 2026, 1,895,815 entries read | CC BY-SA 4.0 and GFDL |
| [Open English WordNet](https://github.com/globalwordnet/english-wordnet), derived from [Princeton WordNet](https://wordnet.princeton.edu) | Synonyms grouped by meaning | 2026 edition, 91,522 lemmas with synonyms | CC BY 4.0, and the WordNet licence |
| [FrequencyWords](https://github.com/hermitdave/FrequencyWords) (OpenSubtitles 2018) | Ordering matches, common words first | 1,656,996 counts | CC BY-SA 4.0 |

## If you share the dictionary

`en.fdict` is adapted from Wiktionary, so sharing it means crediting the sources above and keeping it under CC BY-SA 4.0. [`contrib/CREDITS`](../contrib/CREDITS) does that. Send it along with the file, as the download made by `tools/release.sh` does. This does not affect the code, and using the dictionary yourself needs nothing. `fdict --version` prints the credits.

## What the build changes

- **Links** to words with no entry become plain text. Links to other languages' sections are dropped, so "Latin *dictio*" does not lead to an English page.
- **Examples** are cut to one per sense: a made-up example if there is one, otherwise the shortest quotation, up to 150 characters.
- **Etymologies** lose the flattened family tree some start with, and the list of foreign cognates some end with. The prose stays, with foreign words in italics. Many stop at a bare foreign word, such as "Borrowed from Latin fluor.", or send you to an entry that is not here, such as "see Latin quota." Where Wiktionary itself has the rest it is added, if it says more than the entry does. That fills out about 4,400:
  - The meaning is the one most other etymologies give for that word. If none gives any, it is the first meaning in the word's own entry, for the six languages above. It is left out if it is long, if the definitions or the headword say the same, or if the spelling fits several words.
  - German, Dutch and French words may have changed since they were borrowed. Theirs is given only if it is the only one, or if a later one is the English word: "bidet" was first a pony.
  - What it was made from comes from that entry, if it says so plainly and the parts have meanings that are news, or else from the family tree, if that leaves no doubt. Prefixes and suffixes get a meaning only if that entry gives it, since many have several.
  - Nothing is looked up for words that are only compared, or for names that are spelled like a common word.
- **Word forms.** An entry that only points to another word, such as "plural of shoggoth" or "Alternative spelling of candor", is shown with that word's entry after it; 617,629 are. It is a pointer in the file, not a copy. Pointers are followed to the end, forms go before spellings, and words much rarer than the best match are left out. Abbreviations are not forms, and an entry with any meaning of its own stands alone.
- **Pronunciations** are cut to one American and one British, or a single one if they sound alike.
- **Related words** are cut to the 30 best known.
- **Respellings** are ours. They are worked out from the IPA, and left out if it contains a sound English does not have.
- **WordNet** only adds synonyms. A word that is in WordNet but not Wiktionary has no entry.
- **Rank** comes from the frequency list plus the number of senses and translations. Inflected forms and capitalised spellings rank a little lower.
