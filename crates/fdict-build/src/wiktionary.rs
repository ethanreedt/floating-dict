//! Reads the wiktextract JSONL dump (<https://kaikki.org>) into entry fragments.

use crate::respell::respell;
use fdict_core::markup::*;
use serde::{Deserialize, de::IgnoredAny};
use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    fmt::Write,
};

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
    etymology_templates: Vec<Template>,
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
    form_of: Vec<Word>,
    alt_of: Vec<Word>,
    tags: Vec<String>,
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
struct Template {
    expansion: String,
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
    /// The foreign word a bare origin ends with, then what that was made from.
    roots: Vec<Term>,
    /// Foreign words this origin gives the meaning of.
    meanings: Vec<(Term, String)>,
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
    /// The words this points to, if that is all it does.
    pub points_to: Vec<String>,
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
        roots: roots(&e),
        meanings: meanings(&e),
        pron: pronunciation(&e.sounds),
        pos: part_of_speech(&e.pos),
        forms: forms(&e.forms),
        senses,
        thesaurus: thesaurus(&e.synonyms, &e.word),
        related: list(e.related.iter().chain(&e.derived).chain(words), &e.word, 400),
        weight: e.senses.iter().map(|s| 1 + s.translations.len() as u32).sum::<u32>() + e.translations.len() as u32,
        inflection: e.senses.iter().all(|s| !s.form_of.is_empty()),
        points_to: points_to(&e.senses),
        head: e.word,
    }))
}

/// The words that senses such as "plural of cat" name, or none if any sense
/// has a meaning of its own. An abbreviation is not a form of what it is short
/// for, and may be short for many things.
fn points_to(senses: &[Sense]) -> Vec<String> {
    let mut words = Vec::new();
    for s in senses.iter().filter(|s| !s.glosses.is_empty()) {
        let tagged = s.form_of.first().or(s.alt_of.first()).map(|w| w.word.as_str());
        let Some(to) = tagged.or_else(|| respelled(&s.glosses[0])) else { return Vec::new() };
        // A gloss with a parent sits under a definition.
        if s.glosses.len() > 1 || s.tags.iter().any(|t| t == "abbreviation") {
            return Vec::new();
        }
        if !words.iter().any(|w| w == to) {
            words.push(to.to_owned());
        }
    }
    words
}

/// The word in "Dated spelling of aeon." and "UK standard spelling of analyze.",
/// which the source does not tag as it does other spellings.
fn respelled(gloss: &str) -> Option<&str> {
    let (kind, word) = gloss.split_once(" spelling of ")?;
    // "A new spelling of a word" is a definition.
    let label = !["A ", "An ", "The "].iter().any(|a| kind.starts_with(a));
    (label && kind.split(' ').count() <= 4 && !kind.contains([',', '.', ';'])).then(|| word.strip_suffix('.').unwrap_or(word))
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
    // An empty target stands for a foreign word, which is set in italics.
    let mut found: Vec<(usize, usize, &str)> = if gloss { Vec::new() } else { foreign(text, links) };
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
        if page.is_empty() {
            let _ = write!(out, "{ITALIC}{}{UPRIGHT}", &text[a..b]);
        } else {
            push_link(&mut out, &text[a..b], page);
        }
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

/// Where the foreign words are in an origin: after the name of their language
/// if they stand there, or else where they first turn up outside a quotation.
fn foreign<'a>(text: &str, links: &[Vec<String>]) -> Vec<(usize, usize, &'a str)> {
    let mut found: Vec<(usize, usize, &str)> = Vec::new();
    let mut seen = HashSet::new();
    for term in links.iter().filter_map(|l| Term::of(l)).filter(|t| latin(&t.word)) {
        if !seen.insert(term.clone()) {
            continue;
        }
        let places: Vec<(usize, usize)> = text
            .match_indices(term.word.as_str())
            .map(|(a, _)| (a, a + term.word.len()))
            .filter(|&(a, b)| {
                let before = &text[..a];
                let whole = !before.ends_with(char::is_alphanumeric) && !text[b..].starts_with(char::is_alphanumeric);
                let quoted = before.rfind('“') > before.rfind('”');
                whole && !quoted && found.iter().all(|&(s, e, _)| b <= s || a >= e)
            })
            .collect();
        let named = |&&(a, _): &&(usize, usize)| text[..a].trim_end().ends_with(&term.language);
        match places.iter().filter(named).count() {
            0 => found.extend(places.first().map(|&(a, b)| (a, b, ""))),
            _ => found.extend(places.iter().filter(named).map(|&(a, b)| (a, b, ""))),
        }
    }
    found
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

/// Splits off the flattened family tree that newer dumps put before the prose.
/// Its last line is the headword itself, `own`, after its language.
fn tree_and_prose<'a>(e: &'a Entry, own: &str) -> (&'a str, &'a str) {
    let text = e.etymology_text.as_str();
    if !text.starts_with("Etymology tree\n") {
        return ("", text);
    }
    let end = text.lines().scan(0, |at, l| { *at += l.len() + 1; Some((*at, l)) }).filter(|(_, l)| l.starts_with(own)).last();
    end.and_then(|(at, _)| text.split_at_checked(at)).unwrap_or((text, ""))
}

fn origin(e: &Entry) -> String {
    let (_, prose) = tree_and_prose(e, &format!("English {}", e.word));
    // What follows this heading is a folded-away list of foreign cognates.
    let prose = prose.split("\ncognates, etc").next().unwrap_or("");
    // Stock text on word forms, whose main word is shown with them.
    if prose.trim() == "See the etymology of the corresponding lemma form." {
        return String::new();
    }
    linked(&clean(prose), &e.etymology_links, &e.word, false)
}

/// A word of another language.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
struct Term {
    language: String,
    word: String,
}

impl Term {
    /// Reads a link such as `fluō` to `fluo#Latin`, or to
    /// `Reconstruction:Proto-Italic/-ōs#Proto-Italic:_nouns`.
    fn of(link: &[String]) -> Option<Term> {
        let [word, target, ..] = link else { return None };
        let language = match target.strip_prefix("Reconstruction:") {
            Some(page) => page.split('/').next()?,
            None => target.split_once('#')?.1.split(':').next()?,
        };
        // Other sections of an entry are not languages.
        let other = ["English", "Etymology", "Noun", "Verb", "Adjective", "Adverb", "Pronunciation", "Pronoun", "Proper_noun"];
        let known = !word.is_empty() && !language.is_empty() && !other.iter().any(|o| language.starts_with(o));
        known.then(|| Term { language: language.replace('_', " "), word: word.clone() })
    }

    /// As it stands in the prose: `Latin fluō`.
    fn named(&self) -> String {
        format!("{} {}", self.language, self.word)
    }

    fn is_affix(&self) -> bool {
        self.word.trim_start_matches('*').starts_with('-')
    }

    fn is_prefix(&self) -> bool {
        self.word.ends_with('-')
    }

    /// Only our own alphabet has an italic.
    fn shown(&self) -> String {
        if latin(&self.word) { format!("{ITALIC}{}{UPRIGHT}", self.word) } else { self.word.clone() }
    }
}

fn latin(word: &str) -> bool {
    word.chars().all(|c| !c.is_alphabetic() || c < '\u{370}' || ('\u{1e00}'..'\u{1f00}').contains(&c))
}

/// "Borrowed from Latin fluor." explains little. If the prose stops at a bare
/// foreign word like that, returns the word and, when the family tree leaves
/// no doubt, what it was made from.
fn roots(e: &Entry) -> Vec<Term> {
    let (tree, prose) = tree_and_prose(e, &format!("English {}", e.word));
    let prose = prose.trim().trim_end_matches('.');
    if prose.is_empty() || prose.contains(['“', '\n']) {
        return Vec::new();
    }
    let terms: Vec<Term> = e.etymology_links.iter().filter_map(|l| Term::of(l)).collect();
    let longest = |fits: &dyn Fn(&str) -> bool| terms.iter().filter(|t| fits(&t.named())).max_by_key(|t| t.word.len()).cloned();
    let Some(last) = longest(&|t| prose.ends_with(t)) else { return Vec::new() };

    // The tree lists the ancestors of a word before the word.
    let line_up: Vec<Option<Term>> = tree.lines().skip(1).map(|line| longest(&|t| line.starts_with(t))).collect();
    let Some(at) = line_up.iter().rposition(|t| t.as_ref() == Some(&last)) else { return vec![last] };
    let before = &line_up[..at];
    let parents = match before.last() {
        Some(Some(affix)) if affix.is_affix() && affix.language == last.language => {
            let stem = before.iter().flatten().rfind(|t| t.language == affix.language && !t.is_affix());
            stem.map(|s| vec![s.clone(), affix.clone()])
        }
        // One word per language is a plain line of descent.
        Some(Some(parent)) => {
            let languages: HashSet<_> = before.iter().map(|t| t.as_ref().map(|t| &t.language)).collect();
            (languages.len() == before.len() && !languages.contains(&None)).then(|| vec![parent.clone()])
        }
        _ => None,
    };
    [vec![last], parents.unwrap_or_default()].concat()
}

/// The foreign words an origin explains, as in `Latin fluō (“to flow”)`.
fn meanings(e: &Entry) -> Vec<(Term, String)> {
    let meaning = |t: &Template| {
        let (word, rest) = t.expansion.split_once(" (")?;
        let (meaning, _) = rest.split_once('“')?.1.split_once('”')?;
        let term = e.etymology_links.iter().filter_map(|l| Term::of(l)).find(|t| word == t.word || word == t.named())?;
        // Some affixes repeat themselves: `-ia (“-ia: forming plurals”)`.
        let meaning = meaning.strip_prefix(&term.word).and_then(|m| m.strip_prefix(": ")).unwrap_or(meaning);
        (!t.expansion.contains('\n') && !meaning.is_empty() && meaning.len() <= BRIEF).then(|| (term, meaning.to_owned()))
    };
    e.etymology_templates.iter().filter_map(meaning).collect()
}

/// Longer meanings would bury the origin they are put in.
const BRIEF: usize = 60;

/// A Latin entry, cut down to what helps to explain an English origin.
pub struct Latin {
    /// As the page is titled, without the marks on long vowels.
    page: String,
    word: String,
    etymology: serde_json::Value,
    /// Whether it has a meaning of its own, and is not just a form of a word.
    defined: bool,
    meaning: String,
    /// What it was made from, with the meanings given there.
    parents: Vec<(Term, String)>,
}

pub fn parse_latin(line: &[u8], _: u64) -> serde_json::Result<Option<Latin>> {
    let e: Entry = serde_json::from_slice(line)?;
    if ["name", "character", "symbol"].contains(&e.pos.as_str()) {
        return Ok(None);
    }
    let marked = e.forms.iter().find(|f| f.tags.iter().any(|t| t == "canonical")).map(|f| f.form.as_str());
    let word = marked.unwrap_or(&e.word);
    let sense = e.senses.iter().find(|s| s.form_of.is_empty() && s.alt_of.is_empty() && !s.glosses.is_empty());
    let mut parents = made_from(&e, word);
    if let (None, true, Some(main)) = (sense, parents.is_empty(), e.senses.iter().find_map(|s| s.form_of.first())) {
        parents.push((Term { language: "Latin".into(), word: main.word.clone() }, String::new()));
    }
    Ok(Some(Latin {
        meaning: sense.map(|s| brief(&s.glosses[0])).unwrap_or_default(),
        defined: sense.is_some(),
        parents,
        word: word.to_owned(),
        etymology: e.etymology_number,
        page: e.word,
    }))
}

/// "A roof." as it would stand in an origin: "roof". Empty if it is too long,
/// or only names another word.
fn brief(gloss: &str) -> String {
    const ARTICLES: [&str; 6] = ["A ", "An ", "The ", "a ", "an ", "the "];
    const OPENINGS: [&str; 10] = ["Of", "To", "That", "Like", "Having", "Without", "One", "Someone", "Something", "Containing"];
    let text = clean(gloss.split(';').next().unwrap_or_default()).replace('"', "");
    let text = ARTICLES.iter().find_map(|a| text.strip_prefix(a)).unwrap_or(&text);
    // Affixes repeat themselves: `-tor (“-er: forming agent nouns”)`.
    let text = text.split_once(": ").filter(|(affix, _)| affix.starts_with('-')).map_or(text, |(_, rest)| rest);
    let text = text.trim_end_matches(['.', ':']);
    let whole = text.matches('(').count() == text.matches(')').count();
    if text.len() > BRIEF || !whole || ["synonym of ", "alternative "].iter().any(|r| text.starts_with(r)) {
        return String::new();
    }
    match text.split_once(' ') {
        Some((first, rest)) if OPENINGS.contains(&first) => format!("{} {rest}", first.to_lowercase()),
        _ => text.to_owned(),
    }
}

/// The parts in a Latin origin that is as plain as `From dulcis (“sweet”) +
/// -tūdō.` or `See quotus.` Anything less plain is left alone.
fn made_from(e: &Entry, own: &str) -> Vec<(Term, String)> {
    let (_, prose) = tree_and_prose(e, &format!("Latin {own}"));
    let terms: Vec<Term> = e.etymology_links.iter().filter_map(|l| Term::of(l)).filter(|t| t.language == "Latin").collect();
    let part = |text: &str| {
        let (word, note) = text.split_once(" (").unwrap_or((text, ")"));
        // Past a closing bracket, a meaning belongs to some other word.
        let quote = note.strip_suffix(')')?.split_once('“').filter(|(before, _)| !before.contains(')'));
        let meaning = quote.and_then(|(_, m)| m.split_once('”')).map_or("", |(m, _)| m);
        // "From quota pars" says nothing new about "quota".
        let term = terms.iter().find(|t| t.word == word && word.split(' ').all(|w| w != own))?;
        Some((term.clone(), brief(meaning)))
    };
    let sentence = |text: &str| {
        let text = text.trim().trim_end_matches('.');
        let plain = text.strip_prefix("From ").or_else(|| text.strip_prefix("See "));
        plain.or_else(|| Some(text.split_once("articiple of ")?.1))?.split(" + ").map(part).collect::<Option<Vec<_>>>()
    };
    prose.split(". ").find_map(sentence).unwrap_or_default()
}

/// The Latin entry for a word, unless it could be one of several. With `sole`,
/// being a form of another word as well counts as one of several.
fn look_up<'a>(latin: &'a HashMap<&str, Vec<&Latin>>, term: &Term, sole: bool) -> Option<&'a Latin> {
    if term.language != "Latin" {
        return None;
    }
    let page: String = term.word.chars().map(unmarked).collect();
    let all = latin.get(page.as_str())?;
    // Origins often leave out the marks, so a word without any may be any of
    // those on its page.
    let fits = || all.iter().filter(|l| page == term.word || l.word == term.word);
    let defined = fits().any(|l| l.defined);
    let mut fits = fits().filter(|l| sole || l.defined == defined);
    let first = fits.next()?;
    let same = |l: &&Latin| l.defined == defined && if defined { l.etymology == first.etymology } else { l.parents == first.parents };
    fits.all(same).then_some(first)
}

/// Latin page titles leave out the marks on long and short vowels.
fn unmarked(c: char) -> char {
    const MARKED: &str = "āēīōūȳĀĒĪŌŪȲăĕĭŏŭĂĔĬŎŬ";
    const PLAIN: &[u8] = b"aeiouyAEIOUYaeiouAEIOU";
    MARKED.chars().position(|m| m == c).map_or(c, |i| PLAIN[i].into())
}

/// Finishes the origins that stop at a bare foreign word, with the meaning
/// that most other origins give for it. Latin words that no origin explains
/// are looked up in the Latin entries.
pub fn explain_origins(parts: &mut [Part], latin: &[Latin]) -> usize {
    let mut pages: HashMap<&str, Vec<&Latin>> = HashMap::new();
    for l in latin {
        pages.entry(&l.page).or_default().push(l);
    }
    let mut counts: HashMap<Term, HashMap<String, u32>> = HashMap::new();
    for (term, meaning) in parts.iter_mut().flat_map(|p| p.meanings.drain(..)) {
        *counts.entry(term).or_default().entry(meaning).or_default() += 1;
    }
    let usual = |term: &Term| counts.get(term)?.iter().max_by_key(|(m, n)| (**n, Reverse(m.len()), Reverse(*m))).map(|(m, _)| m);
    let mut done = 0;
    for p in parts {
        let Some((last, tree)) = p.roots.split_first() else { continue };
        // "From Latin līctor (“lictor (an officer)”)" is no help.
        let circular = |m: &str| m.split(", ").any(|m| m.split(" (").next().unwrap_or(m).eq_ignore_ascii_case(&p.head));
        let entry = |t: &Term, sole| look_up(&pages, t, sole).map_or("", |l| &l.meaning);
        let note = |m: &str| if m.is_empty() || circular(m) { String::new() } else { format!(" (“{m}”)") };
        let usual = |t: &Term| usual(t).map_or("", String::as_str);
        let first = |of: [&str; 3]| note(of.into_iter().find(|m| !m.is_empty()).unwrap_or(""));

        let mut more = first([usual(last), entry(last, false), ""]);
        // A Latin affix may have several meanings, and only one is right here.
        let vague = |t: &Term| t.language == "Latin" && (t.is_affix() || t.is_prefix());
        let mut parents: Vec<(&Term, String)> = tree.iter().map(|t| (t, if vague(t) { String::new() } else { note(usual(t)) })).collect();
        // "plicāre (“to fold”), from plicō (“to fold”)" says it twice.
        if let Some(l) = look_up(&pages, last, false) && !l.parents.is_empty() && (l.defined || more.is_empty()) {
            let meaning = |t: &Term, given: &str| if vague(t) { note(given) } else { first([given, usual(t), entry(t, true)]) };
            parents = l.parents.iter().map(|(t, given)| (t, meaning(t, given))).collect();
        }
        for (i, (t, meaning)) in parents.iter().enumerate() {
            more += if i == 0 { ", from " } else { " + " };
            if t.language != last.language {
                more = more + &t.language + " ";
            }
            more = more + &t.shown() + meaning;
        }
        if !more.is_empty() {
            let stop = p.origin.ends_with('.');
            p.origin.truncate(p.origin.trim_end_matches('.').len());
            p.origin += &more;
            p.origin.push_str(if stop { "." } else { "" });
            done += 1;
        }
    }
    done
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
        assert_eq!(p.origin, "From Latin \x06dictiō\x07. By surface analysis, \x01diction\x02 + -ary.");
    }

    #[test]
    fn a_bare_origin_is_explained_from_its_tree_and_from_others() {
        let fluor = part(r##"{"word":"fluor","pos":"noun","senses":[{"glosses":["A flow."]}],
            "etymology_text":"Etymology tree\nProto-Indo-European *bʰlewH-der.\nLatin fluō\nProto-Italic *-ōs\nLatin -or\nLatin fluorbor.\nEnglish fluor\nBorrowed from Latin fluor.",
            "etymology_links":[["*bʰlewH-","Reconstruction:Proto-Indo-European/bʰlewH-#Proto-Indo-European:_overflow"],["fluō","fluo#Latin"],
                ["*-ōs","Reconstruction:Proto-Italic/-ōs#Proto-Italic:_nouns"],["-or","-or#Latin"],["fluor","fluor#Latin"],["fluor","fluor#Latin"]]}"##);
        let fluent = part(r##"{"word":"fluent","pos":"adj","senses":[{"glosses":["Flowing."]}],"etymology_text":"From Latin fluēns, from fluō (“to flow”).",
            "etymology_links":[["fluēns","fluens#Latin"],["fluō","fluo#Latin"]],"etymology_templates":[{"name":"m","expansion":"fluō (“to flow”)"}]}"##);
        let mut parts = [fluor, fluent];
        assert_eq!(explain_origins(&mut parts, &[]), 1);
        assert_eq!(parts[0].origin, "Borrowed from Latin \x06fluor\x07, from \x06fluō\x07 (“to flow”) + \x06-or\x07.");
        assert_eq!(parts[1].origin, "From Latin \x06fluēns\x07, from \x06fluō\x07 (“to flow”).");
    }

    #[test]
    fn a_latin_word_no_origin_explains_is_looked_up() {
        let latin = |json: &str| parse_latin(json.as_bytes(), 0).unwrap().unwrap();
        let entries = [
            latin(r##"{"word":"quota","pos":"noun","etymology_number":"1","etymology_text":"From quota pars. See quotus.",
                "etymology_links":[["quota pars","quota pars#Latin"],["quotus","quotus#Latin"]],"senses":[{"glosses":["A percentage of yield owed to the authority as a form of taxation"]}]}"##),
            latin(r##"{"word":"quota","pos":"adj","etymology_number":"2","senses":[{"glosses":["inflection of quotus:"],"form_of":[{"word":"quotus"}]}]}"##),
            latin(r##"{"word":"quotus","pos":"adj","senses":[{"glosses":["A certain number; how many."]}]}"##),
            latin(r##"{"word":"arrogantia","pos":"noun","etymology_text":"From arrogāns (“claiming”) + -ia.","etymology_links":[["arrogāns","arrogans#Latin"],["-ia","-ia#Latin"]],
                "senses":[{"glosses":["arrogance (pride), presumption"]}]}"##),
            latin(r##"{"word":"pediculus","pos":"noun","etymology_text":"From pēs (“foot”) + -culus (diminutive ending), akin to pedum (“crook”).",
                "etymology_links":[["pēs","pes#Latin"],["-culus","-culus#Latin"],["pedum","pedum#Latin"]],"senses":[{"glosses":["little foot"]}]}"##),
            latin(r##"{"word":"liber","pos":"noun","etymology_number":"1","senses":[{"glosses":["book"]}]}"##),
            latin(r##"{"word":"liber","pos":"adj","etymology_number":"2","forms":[{"form":"līber","tags":["canonical"]}],"senses":[{"glosses":["free"]}]}"##),
            latin(r##"{"word":"plicare","pos":"verb","forms":[{"form":"plicāre","tags":["canonical"]}],"senses":[{"glosses":["infinitive of plicō"],"form_of":[{"word":"plicō"}]}]}"##),
        ];
        let origin = |head: &str, text: &str, word: &str| {
            let page: String = word.chars().map(unmarked).collect();
            let mut p = [part(&format!(r##"{{"word":"{head}","pos":"noun","senses":[{{"glosses":["x"]}}],"etymology_text":"{text}","etymology_links":[["{word}","{page}#Latin"]]}}"##))];
            explain_origins(&mut p, &entries);
            p[0].origin.replace([ITALIC, UPRIGHT], "")
        };
        assert_eq!(origin("quota", "From Latin quota pars; see Latin quota.", "quota"), "From Latin quota pars; see Latin quota, from quotus (“certain number”).");
        // No meaning that only repeats the headword, and none for an affix.
        assert_eq!(origin("arrogance", "From Latin arrogantia.", "arrogantia"), "From Latin arrogantia, from arrogāns (“claiming”) + -ia.");
        assert_eq!(origin("x", "From Latin pediculus.", "pediculus"), "From Latin pediculus (“little foot”), from pēs (“foot”) + -culus.");
        // Without its marks it could be either word.
        assert_eq!(origin("x", "From Latin līber.", "līber"), "From Latin līber (“free”).");
        assert_eq!(origin("x", "From Latin liber.", "liber"), "From Latin liber.");
        assert_eq!(origin("ply", "From Latin plicāre.", "plicāre"), "From Latin plicāre, from plicō.");
    }

    #[test]
    fn latin_meanings_are_cut_to_fit_an_origin() {
        assert_eq!(brief("A roof."), "roof");
        assert_eq!(brief("Of or pertaining to the sea; marine"), "of or pertaining to the sea");
        assert_eq!(brief("Trojan, of Troy"), "Trojan, of Troy");
        assert_eq!(brief("-er: forming agent nouns"), "forming agent nouns");
        assert_eq!(brief("dubitancy (doubt; hesitation)"), "");
        assert_eq!(brief("synonym of obnoxius"), "");
        assert_eq!(brief(&"long ".repeat(20)), "");
    }

    #[test]
    fn foreign_words_are_told_from_english_ones() {
        let link = |word: &str, target: &str| vec![word.to_owned(), target.to_owned()];
        let links = [link("piano", "piano#Italian"), link("piano", "piano#Italian"), link("etymology 2", "piano#Etymology_2"), link("fjord", "fjord#Danish")];
        let text = "Short for piano, from Italian piano (“soft, fjord”); see etymology 2.";
        assert_eq!(linked(text, &links, "piano", false), "Short for piano, from Italian \x06piano\x07 (“soft, fjord”); see etymology 2.");
        let links = [link("*ferþuz", "Reconstruction:Proto-Germanic/ferþuz")];
        assert_eq!(linked("From Proto-Germanic *ferþuz.", &links, "ford", false), "From Proto-Germanic \x06*ferþuz\x07.");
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
