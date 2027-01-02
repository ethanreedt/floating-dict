#!/bin/sh
# Downloads the open data fdict is built from. Files already present are kept;
# pass --refresh to fetch them again. Interrupted downloads resume.
set -eu

dir=${XDG_CACHE_HOME:-$HOME/.cache}/fdict/sources
mkdir -p "$dir"
cd "$dir"
[ "${1:-}" = --refresh ] && rm -rf wiktionary-*.jsonl.gz frequency-en.txt wordnet

fetch() { # name url
    [ -e "$1" ] && { echo "have  $1"; return; }
    echo "fetch $1"
    curl -fL --retry 3 -C - --progress-bar -o "$1.part" "$2"
    mv "$1.part" "$1"
}

# Wiktionary, extracted by wiktextract; about 530 MB, rebuilt regularly.
fetch wiktionary-en.jsonl.gz \
    https://kaikki.org/dictionary/English/kaikki.org-dictionary-English.jsonl.gz
# Its entries for the languages English took most from, which explain the
# foreign words in origins; 320 MB.
while read -r code page name; do
    fetch "wiktionary-$code.jsonl.gz" \
        "https://kaikki.org/dictionary/$page/kaikki.org-dictionary-$name.jsonl.gz"
done <<END
la Latin Latin
de German German
nl Dutch Dutch
fr French French
ang Old%20English OldEnglish
non Old%20Norse OldNorse
END
# Word counts from film and television subtitles; 20 MB.
fetch frequency-en.txt \
    https://raw.githubusercontent.com/hermitdave/FrequencyWords/master/content/2018/en/en_full.txt
# Open English WordNet; 9 MB.
if [ ! -d wordnet ]; then
    fetch wordnet.zip \
        https://github.com/globalwordnet/english-wordnet/releases/download/2026-edition/english-wordnet-2026-json.zip
    rm -rf wordnet.part
    unzip -jqo wordnet.zip 'src/yaml/*.json' -d wordnet.part
    mv wordnet.part wordnet
    rm wordnet.zip
fi
echo "Sources are in $dir"
