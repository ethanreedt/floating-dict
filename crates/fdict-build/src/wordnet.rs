//! Reads Open English WordNet's JSON release: a folder of `entries-*.json`
//! (lemma to senses) and `<pos>.<topic>.json` (synset to members and meaning).

use serde::Deserialize;
use std::{collections::{BTreeMap, HashMap}, fs, io, path::Path};

#[derive(Deserialize)]
struct Synset {
    #[serde(default)]
    definition: Vec<String>,
    #[serde(default)]
    members: Vec<String>,
}

#[derive(Deserialize)]
struct Lexeme {
    #[serde(default)]
    sense: Vec<SenseRef>,
}

#[derive(Deserialize)]
struct SenseRef {
    synset: String,
}

/// Lemma to its groups of synonyms, commonest meaning first.
pub type Thesaurus = HashMap<String, Vec<(String, Vec<String>)>>;

pub fn load(dir: &Path) -> io::Result<Thesaurus> {
    let mut lemmas: Vec<BTreeMap<String, BTreeMap<String, Lexeme>>> = Vec::new();
    let mut synsets: HashMap<String, Synset> = HashMap::new();
    for file in fs::read_dir(dir)? {
        let path = file?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if !name.ends_with(".json") || name == "frames.json" {
            continue;
        }
        let bytes = fs::read(&path)?;
        let context = |e| io::Error::other(format!("{}: {e}", path.display()));
        if name.starts_with("entries-") {
            lemmas.push(serde_json::from_slice(&bytes).map_err(context)?);
        } else {
            synsets.extend(serde_json::from_slice::<HashMap<String, Synset>>(&bytes).map_err(context)?);
        }
    }
    let mut out = Thesaurus::new();
    for (lemma, by_pos) in lemmas.into_iter().flatten() {
        let mut groups = Vec::new();
        for sense in by_pos.values().flat_map(|l| &l.sense) {
            let Some(set) = synsets.get(&sense.synset) else { continue };
            let words: Vec<String> = set.members.iter().filter(|m| **m != lemma).cloned().collect();
            if !words.is_empty() {
                groups.push((set.definition.first().cloned().unwrap_or_default(), words));
            }
        }
        if !groups.is_empty() {
            out.insert(lemma, groups);
        }
    }
    Ok(out)
}
