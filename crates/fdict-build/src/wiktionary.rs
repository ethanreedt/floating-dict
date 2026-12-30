//! Reads the wiktextract JSONL dump (<https://kaikki.org>) into entry fragments.

use crate::respell::respell;
use fdict_core::markup::*;
use serde::{Deserialize, de::IgnoredAny};
use std::{collections::HashSet, fmt::Write};

#[derive(Deserialize)]
#[serde(default)]
#[derive(Default)]
struct Entry {
    word: String,
    pos: String,
    senses: Vec<Sense>,
    sounds: Vec<Sound>,
    forms: Vec<Form>,
    etymology_text: String,
    etymology_links: Vec<Vec<String>>,
    etymology_number: serde_json::Value,
    derived: Vec<Word>,
    related: Vec<Word>,
    synonyms: Vec<Word>,
    translations: Vec<IgnoredAny>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Sense {
    glosses: Vec<String>,
    raw_glosses: Vec<String>,
    links: Vec<Vec<String>>,
    synonyms: Vec<Word>,
    antonyms: Vec<Word>,
    derived: Vec<Word>,
    examples: Vec<Example>,
    form_of: Vec<IgnoredAny>,
    translations: Vec<IgnoredAny>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Sound {
    ipa: String,
    tags: Vec<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Form {
    form: String,
    tags: Vec<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Word {
    word: String,
    sense: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Example {
    text: String,
    r#type: String,
}

/// What one dump line contributes to a headword.
pub struct Part {
    pub head: String,
    /// Position in the dump, which is page order.
    pub seq: u64,
    pub etymology: String,
    pub origin: String,
    pub pron: String,
    pub pos: &'static str,
    pub forms: String,
    pub senses: String,
    pub thesaurus: String,
    pub related: String,
    /// Senses plus translations: a stand-in for how important a word is when
    /// the frequency list has never seen it.
    pub weight: u32,
    pub inflection: bool,
}

pub fn parse(line: &[u8], seq: u64) -> serde_json::Result<Option<Part>> {
    let e: Entry = serde_json::from_slice(line)?;
    let senses = senses(&e);
    if senses.is_empty() || e.word.trim().is_empty() || e.word.len() > 255 {
        return Ok(None);
    }
    let words = e.senses.iter().flat_map(|s| &s.derived);
    Ok(Some(Part {
        seq,
        etymology: match &e.etymology_number {
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Number(n) => n.to_string(),
            _ => String::new(),
        },
        origin: origin(&e),
        pron: pronunciation(&e.sounds),
        pos: part_of_speech(&e.pos),
        forms: forms(&e.forms),
        senses,
        thesaurus: thesaurus(&e.synonyms, &e.word),
        related: list(e.related.iter().chain(&e.derived).chain(words), &e.word, 400),
        weight: e.senses.iter().map(|s| 1 + s.translations.len() as u32).sum::<u32>() + e.translations.len() as u32,
        inflection: e.senses.iter().all(|s| !s.form_of.is_empty()),
        head: e.word,
    }))
}

fn part_of_speech(pos: &str) -> &'static str {
    match pos {
        "noun" => "noun",
        "verb" => "verb",
        "adj" => "adjective",
        "adv" => "adverb",
        "name" => "proper noun",
        "intj" => "interjection",
        "prep" => "preposition",
        "postp" => "postposition",
        "pron" => "pronoun",
        "det" => "determiner",
        "conj" => "conjunction",
        "num" => "numeral",
        "article" => "article",
        "particle" => "particle",
        "prefix" => "prefix",
        "suffix" => "suffix",
        "infix" | "interfix" | "circumfix" | "affix" => "affix",
        "phrase" => "phrase",
        "prep_phrase" => "prepositional phrase",
        "proverb" => "proverb",
        "contraction" => "contraction",
        "abbrev" => "abbreviation",
        "character" => "letter",
        "symbol" => "symbol",
        "punct" => "punctuation",
        _ => "other",
    }
}

/// Text on one line, free of the bytes the markup uses.
fn clean(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for word in s.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()) {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

fn senses(e: &Entry) -> String {
    let mut out = String::new();
    let mut path: Vec<&str> = Vec::new();
    let mut count = [0usize; SENSE.len()];
    // Subsenses repeat their parent's synonyms; list each word once.
    let mut listed: HashSet<&str> = HashSet::new();
    for s in &e.senses {
        let depth = s.glosses.len().min(SENSE.len());
        let shared = path.iter().zip(&s.glosses).take_while(|(a, b)| **a == b.as_str()).count();
        if depth == 0 || shared >= depth {
            continue;
        }
        path = s.glosses.iter().map(String::as_str).collect();
        for level in shared..depth {
            count[level] += 1;
            count[level + 1..].fill(0);
            // Levels deeper than we show are folded into the last one.
            let at = if level + 1 == depth { s.glosses.len() - 1 } else { level };
            let gloss = clean(&s.glosses[at]);
            let label = s.raw_glosses.get(at).map(|raw| label(&clean(raw), &gloss)).unwrap_or_default();
            let _ = writeln!(out, "{}{}\t{label}{}", SENSE[level] as char, number(level, count[level]), linked(&gloss, &s.links, &e.word, true));
        }
        if let Some(x) = example(&s.examples) {
            let _ = writeln!(out, "{}{x}", EXAMPLE as char);
        }
        for (kind, words) in [(SYN, &s.synonyms), (ANT, &s.antonyms)] {
            let fresh: Vec<&Word> = words.iter().filter(|w| listed.insert(&w.word)).collect();
            let words = list(fresh.into_iter(), &e.word, 12);
            if !words.is_empty() {
                let _ = writeln!(out, "{}{words}", kind as char);
            }
        }
    }
    out
}

fn number(level: usize, n: usize) -> String {
    match level {
        0 => n.to_string(),
        1 if n <= 26 => char::from(b'a' + n as u8 - 1).to_string(),
        2 if n <= 10 => ["i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x"][n - 1].to_owned(),
        _ => n.to_string(),
    }
}

/// `(archaic, nautical) A rope.` minus `A rope.` leaves the usage label.
fn label(raw: &str, gloss: &str) -> String {
    let Some(prefix) = raw.strip_suffix(gloss) else { return String::new() };
    let text = prefix.trim().trim_start_matches('(').trim_end_matches(')').trim();
    if text.is_empty() || text == "countable" { String::new() } else { format!("{LABEL}{text}{UNLABEL} ") }
}

/// Marks up the words of `text` that Wiktionary links. The final pass drops
/// links to words that have no entry.
fn linked(text: &str, links: &[Vec<String>], own: &str, gloss: bool) -> String {
    let mut found: Vec<(usize, usize, &str)> = Vec::new();
    for link in links {
        let [shown, target, ..] = &link[..] else { continue };
        let (page, section) = target.split_once('#').unwrap_or((target, ""));
        if shown.is_empty() || page.is_empty() || page == own || page.contains([':', '/']) || !english(section, gloss) {
            continue;
        }
        let free = |a: usize, b: usize| found.iter().all(|&(s, e, _)| b <= s || a >= e);
        let at = text.match_indices(shown.as_str()).map(|(a, _)| (a, a + shown.len())).find(|&(a, b)| {
            let starts = !text[..a].ends_with(char::is_alphanumeric);
            starts && free(a, b)
        });
        if let Some((a, mut b)) = at {
            // Like Wiktionary, link the whole of "languages" for [[language]]s.
            b += text[b..].bytes().take_while(u8::is_ascii_lowercase).count();
            if free(a, b) {
                found.push((a, b, page));
            }
        }
    }
    found.sort_unstable();
    let (mut out, mut from) = (String::with_capacity(text.len() + 16), 0);
    for (a, b, page) in found {
        out.push_str(&text[from..a]);
        push_link(&mut out, &text[a..b], page);
        from = b;
    }
    out + &text[from..]
}

/// Whether a link's section can be in an English entry. Glosses link to bare
/// or part-of-speech sections; etymologies must say `English`, since a bare
/// link there usually means some other language.
fn english(section: &str, gloss: bool) -> bool {
    let s = section.trim_start_matches(':');
    s.starts_with("English")
        || gloss && (s.is_empty()
            || ["Noun", "Verb", "Adj", "Adv", "Etymology", "Pro", "Prep", "Inter", "Num", "Det", "Conj"]
                .iter()
                .any(|p| s.starts_with(p)))
}

fn push_link(out: &mut String, shown: &str, target: &str) {
    out.push(LINK);
    out.push_str(shown);
    if shown != target {
        out.push(TO);
        out.push_str(target);
    }
    out.push(END);
}

fn list<'a>(words: impl Iterator<Item = &'a Word>, own: &str, limit: usize) -> String {
    let mut seen = HashSet::new();
    let mut out = String::new();
    for w in words.map(|w| w.word.trim()) {
        // Brackets mean the extractor caught half a template.
        if w.is_empty() || w == own || w.contains(['[', ']', ',', '\n', '\t']) || w.contains(char::is_control) || !seen.insert(w) {
            continue;
        }
        if seen.len() > limit {
            break;
        }
        if !out.is_empty() {
            out.push_str(", ");
        }
        push_link(&mut out, w, w);
    }
    out
}

/// Synonyms given for the whole entry, grouped by the meaning they are for.
fn thesaurus(words: &[Word], own: &str) -> String {
    let mut out = String::new();
    let mut meanings: Vec<&str> = Vec::new();
    for w in words {
        if !meanings.contains(&w.sense.as_str()) {
            meanings.push(&w.sense);
        }
    }
    for m in meanings {
        let group = list(words.iter().filter(|w| w.sense == m), own, 24);
        if !group.is_empty() {
            let _ = writeln!(out, "{}{}\t{group}", THESAURUS as char, clean(m));
        }
    }
    out
}

/// A made-up usage example beats a quotation, and short beats long.
fn example(examples: &[Example]) -> Option<String> {
    examples
        .iter()
        .filter(|x| (8..=150).contains(&x.text.len()) && !x.text.contains('\n'))
        .min_by_key(|x| (x.r#type != "example", x.text.len()))
        .map(|x| clean(&x.text))
}

fn forms(forms: &[Form]) -> String {
    const SHOWN: [&str; 6] = ["plural", "past", "participle", "comparative", "superlative", "third-person"];
    const HIDDEN: [&str; 8] = ["alternative", "obsolete", "archaic", "dialectal", "nonstandard", "rare", "table-tags", "canonical"];
    let mut out: Vec<&str> = Vec::new();
    for f in forms {
        let has = |set: &[&str]| f.tags.iter().any(|t| set.contains(&t.as_str()));
        if has(&SHOWN) && !has(&HIDDEN) && f.form != "-" && f.form.len() < 40 && !out.contains(&f.form.as_str()) && out.len() < 5 {
            out.push(&f.form);
        }
    }
    clean(&out.join(", "))
}

/// At most one American and one British transcription, or one general one.
fn pronunciation(sounds: &[Sound]) -> String {
    const US: [&str; 3] = ["US", "General-American", "North-America"];
    const UK: [&str; 3] = ["UK", "Received-Pronunciation", "British"];
    let is = |s: &Sound, set: &[&str]| s.tags.iter().any(|t| set.contains(&t.as_str()));
    let pick = |want: &dyn Fn(&Sound) -> bool| {
        let mut all = sounds.iter().filter(|s| s.ipa.len() > 2 && !s.ipa.contains('-') && want(s));
        // Slashes hold the broad transcription; brackets are fine detail.
        all.clone().find(|s| s.ipa.starts_with('/')).or_else(|| all.next()).map(|s| clean(&s.ipa))
    };
    let us = pick(&|s| is(s, &US));
    let uk = pick(&|s| is(s, &UK));
    let any = pick(&|s| s.tags.is_empty()).or_else(|| pick(&|_| true));
    let chosen = match (us, uk) {
        (Some(us), Some(uk)) if us != uk => vec![(us, "US"), (uk, "UK")],
        (Some(ipa), Some(_)) => vec![(ipa, "")],
        (Some(us), None) if any.as_ref() == Some(&us) => vec![(us, "")],
        (Some(us), None) => vec![(us, "US")],
        (None, Some(uk)) if any.as_ref() == Some(&uk) => vec![(uk, "")],
        (None, uk) => any.or(uk).map(|ipa| (ipa, "")).into_iter().collect(),
    };
    let mut said: Vec<(String, &str, String)> =
        chosen.into_iter().map(|(ipa, accent)| { let r = respell(&ipa).unwrap_or_default(); (ipa, accent, r) }).collect();
    // /fɹi/ and /fɹiː/ are one pronunciation written two ways.
    if let [a, b] = &said[..] && a.2 == b.2 && !a.2.is_empty() {
        said.truncate(1);
        said[0].1 = "";
    }
    said.iter().map(|(ipa, accent, r)| format!("{}{ipa}\t{accent}\t{r}\n", PRON as char)).collect()
}

fn origin(e: &Entry) -> String {
    let mut text = e.etymology_text.as_str();
    // Newer dumps put a flattened family tree first. Its last line is the
    // headword itself, and the prose follows.
    if text.starts_with("Etymology tree\n") {
        let own = format!("English {}", e.word);
        let end = text.lines().scan(0, |at, l| { *at += l.len() + 1; Some((*at, l)) }).filter(|(_, l)| l.starts_with(&own)).last();
        text = end.map_or("", |(at, _)| text.get(at..).unwrap_or(""));
    }
    // What follows this heading is a folded-away list of foreign cognates.
    let text = text.split("\ncognates, etc").next().unwrap_or("");
    linked(&clean(text), &e.etymology_links, &e.word, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(json: &str) -> Part {
        parse(json.as_bytes(), 0).unwrap().unwrap()
    }

    #[test]
    fn numbers_nested_senses_and_links_words() {
        let p = part(r##"{"word":"free","pos":"adj","etymology_number":"1","senses":[
            {"glosses":["Unconstrained."],"raw_glosses":["(social) Unconstrained."],"links":[["Unconstrained","unconstrained"]],"synonyms":[{"word":"unfettered"}]},
            {"glosses":["Unconstrained.","Not enslaved."],"links":[["Unconstrained","unconstrained"],["enslaved","enslave#Verb"]],"synonyms":[{"word":"unfettered"}],
             "examples":[{"text":"a very long quotation indeed","type":"quotation"},{"text":"a free man","type":"example"}]},
            {"glosses":["Costing nothing."],"links":[["nothing","nihil#Latin"]]},
            {"glosses":["Of many languages."],"links":[["language","language"]]}]}"##);
        assert_eq!(p.senses, "1\
            1\t\x04social\x05 \x01Unconstrained\x03unconstrained\x02.\n\
            Y\x01unfettered\x02\n\
            2a\tNot \x01enslaved\x03enslave\x02.\n\
            Xa free man\n\
            12\tCosting nothing.\n\
            13\tOf many \x01languages\x03language\x02.\n");
        assert_eq!((p.pos, p.etymology.as_str(), p.inflection), ("adjective", "1", false));
    }

    #[test]
    fn strips_the_etymology_tree() {
        let p = part(r##"{"word":"dictionary","pos":"noun","senses":[{"glosses":["A book."]}],
            "etymology_text":"Etymology tree\nLatin dictiō\nEnglish dictionary\nFrom Latin dictiō. By surface analysis, diction + -ary.\ncognates, etc\nmany",
            "etymology_links":[["dictiō","dictio#Latin"],["diction","diction#English"]]}"##);
        assert_eq!(p.origin, "From Latin dictiō. By surface analysis, \x01diction\x02 + -ary.");
    }

    #[test]
    fn keeps_accents_apart_only_when_they_differ() {
        let sound = |ipa: &str, tag: &str| Sound { ipa: ipa.into(), tags: vec![tag.into()] };
        assert_eq!(pronunciation(&[sound("/ˈkæt/", "UK"), sound("[ˈkʰæt]", "US"), sound("/ˈkæt/", "US")]), "P/ˈkæt/\t\tkat\n");
        assert_eq!(pronunciation(&[sound("/bɑːθ/", "UK"), sound("/bæθ/", "US")]), "P/bæθ/\tUS\tbath\nP/bɑːθ/\tUK\tbahth\n");
        assert_eq!(pronunciation(&[sound("/fɹiː/", "UK"), sound("/fɹi/", "US")]), "P/fɹi/\t\tfree\n");
    }

    #[test]
    fn a_word_is_not_its_own_synonym() {
        let p = part(r#"{"word":"cat","pos":"noun","senses":[{"glosses":["x"]}],"synonyms":[{"word":"cat"},{"word":"kitty"}]}"#);
        assert_eq!(p.thesaurus, "T\t\x01kitty\x02\n");
    }

    #[test]
    fn marks_inflections() {
        assert!(part(r#"{"word":"cats","pos":"noun","senses":[{"glosses":["plural of cat"],"form_of":[{"word":"cat"}]}]}"#).inflection);
    }
}
