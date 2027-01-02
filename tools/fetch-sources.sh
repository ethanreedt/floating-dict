#!/bin/sh
# Downloads the open data fdict is built from. Files already present are kept;
# pass --refresh to fetch them again. Interrupted downloads resume.
set -eu

dir=${XDG_CACHE_HOME:-$HOME/.cache}/fdict/sources
mkdir -p "$dir"
cd "$dir"
[ "${1:-}" = --refresh ] && rm -rf wiktionary-en.jsonl.gz wiktionary-la.jsonl.gz frequency-en.txt wordnet

fetch() { # name url
    [ -e "$1" ] && { echo "have  $1"; return; }
    echo "fetch $1"
    curl -fL --retry 3 -C - --progress-bar -o "$1.part" "$2"
    mv "$1.part" "$1"
}

# Wiktionary, extracted by wiktextract; about 530 MB, rebuilt regularly.
fetch wiktionary-en.jsonl.gz \
    https://kaikki.org/dictionary/English/kaikki.org-dictionary-English.jsonl.gz
# Its Latin entries, which explain the Latin words in origins; 110 MB.
fetch wiktionary-la.jsonl.gz \
    https://kaikki.org/dictionary/Latin/kaikki.org-dictionary-Latin.jsonl.gz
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
