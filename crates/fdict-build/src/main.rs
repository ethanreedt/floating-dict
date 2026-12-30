//! Compiles the open dictionary sources into the single file `fdict` maps.

mod respell;
mod wiktionary;
mod wordnet;

use fdict_core::{dict, dict::Record, fold, markup::*};
use std::{
    collections::HashMap,
    env, fs,
    io::{self, BufRead, BufReader, BufWriter, Read},
    path::PathBuf,
    process::ExitCode,
    sync::{Mutex, mpsc},
    thread,
    time::Instant,
};
use wiktionary::Part;

const USAGE: &str = "\
Usage: fdict-build [--sources DIR] [--output FILE]

Compiles the dictionary that fdict reads. Get the sources first with
tools/fetch-sources.sh.

  --sources DIR   where the sources are  [~/.cache/fdict/sources]
  --output FILE   where to write         [~/.local/share/fdict/en.fdict]";

fn main() -> ExitCode {
    let mut sources = env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".cache"))
        .join("fdict/sources");
    let mut output = fdict_core::default_dict_path();
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match (arg.as_str(), args.next()) {
            ("--sources", Some(v)) => sources = v.into(),
            ("--output", Some(v)) => output = v.into(),
            ("-h" | "--help", _) => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            _ => {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
        }
    }
    match build(&sources, &output) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("fdict-build: {e}");
            ExitCode::FAILURE
        }
    }
}

fn build(sources: &std::path::Path, output: &std::path::Path) -> io::Result<()> {
    let start = Instant::now();
    let step = |what: &str| eprintln!("{:6.1}s  {what}", start.elapsed().as_secs_f32());
    let open = |name: &str| {
        let path = sources.join(name);
        fs::File::open(&path).map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))
    };

    let dump = open("wiktionary-en.jsonl.gz")?;
    let (thesaurus, frequency) = thread::scope(|s| {
        let t = s.spawn(|| wordnet::load(&sources.join("wordnet")));
        let f = frequency(open("frequency-en.txt")?)?;
        io::Result::Ok((t.join().unwrap()?, f))
    })?;
    step(&format!("read {} WordNet lemmas, {} word counts", thesaurus.len(), frequency.len()));

    let mut parts = parse_dump(dump)?;
    parts.sort_unstable_by(|a, b| (&a.head, a.seq).cmp(&(&b.head, b.seq)));
    step(&format!("parsed {} Wiktionary entries", parts.len()));

    let groups: Vec<&[Part]> = parts.chunk_by(|a, b| a.head == b.head).collect();
    let mut ranks: HashMap<String, u8> = HashMap::with_capacity(groups.len());
    for g in &groups {
        let r = ranks.entry(fold(&g[0].head)).or_default();
        *r = (*r).max(rank(g, &frequency));
    }
    let cores = thread::available_parallelism().map_or(4, |n| n.get());
    let mut records: Vec<Record> = thread::scope(|s| {
        let work: Vec<_> = groups
            .chunks(groups.len().div_ceil(cores).max(1))
            .map(|chunk| s.spawn(|| chunk.iter().map(|g| assemble(g, &thesaurus, &frequency, &ranks)).collect::<Vec<_>>()))
            .collect();
        work.into_iter().flat_map(|w| w.join().unwrap()).collect()
    });
    step(&format!("assembled {} headwords", records.len()));

    // Write beside the target and rename, so a running fdict keeps its old map.
    fs::create_dir_all(output.parent().unwrap_or(std::path::Path::new(".")))?;
    let partial = output.with_extension("partial");
    let mut out = BufWriter::with_capacity(1 << 20, fs::File::create(&partial)?);
    dict::write(&mut out, &mut records)?;
    out.into_inner()?.sync_all()?;
    fs::rename(&partial, output)?;
    step(&format!("wrote {} ({} MB)", output.display(), fs::metadata(output)?.len() / 1_000_000));
    Ok(())
}

/// Lines of `word count`.
fn frequency(file: fs::File) -> io::Result<HashMap<String, u32>> {
    let mut out = HashMap::new();
    for line in BufReader::new(file).lines() {
        let line = line?;
        if let Some((word, count)) = line.split_once(' ')
            && let Ok(count) = count.trim().parse()
        {
            out.insert(word.to_owned(), count);
        }
    }
    Ok(out)
}

/// One thread unzips; the rest parse whole blocks of lines.
fn parse_dump(file: fs::File) -> io::Result<Vec<Part>> {
    const BLOCK: usize = 4 << 20;
    let workers = thread::available_parallelism().map_or(4, |n| n.get()).saturating_sub(1).max(1);
    let (send, receive) = mpsc::sync_channel::<(u64, Vec<u8>)>(workers * 2);
    let receive = Mutex::new(receive);
    thread::scope(|s| {
        let pool: Vec<_> = (0..workers)
            .map(|_| {
                s.spawn(|| {
                    // Keep receiving after an error, or the reader would block.
                    let mut parts: serde_json::Result<Vec<Part>> = Ok(Vec::new());
                    loop {
                        let next = receive.lock().unwrap().recv();
                        let Ok((block, bytes)) = next else { return parts };
                        for (i, line) in bytes.split(|&b| b == b'\n').enumerate().filter(|(_, l)| !l.is_empty()) {
                            let Ok(all) = &mut parts else { break };
                            match wiktionary::parse(line, block << 32 | i as u64) {
                                Ok(part) => all.extend(part),
                                Err(e) => parts = Err(e),
                            }
                        }
                    }
                })
            })
            .collect();
        let read = (|| {
            let mut gz = flate2::read::MultiGzDecoder::new(BufReader::with_capacity(1 << 20, file));
            let mut carry = Vec::new();
            for block in 0.. {
                let mut bytes = std::mem::take(&mut carry);
                if gz.by_ref().take(BLOCK as u64).read_to_end(&mut bytes)? == 0 {
                    let _ = send.send((block, bytes));
                    break;
                }
                let end = bytes.iter().rposition(|&b| b == b'\n').map_or(0, |n| n + 1);
                carry = bytes.split_off(end);
                if send.send((block, bytes)).is_err() {
                    break;
                }
            }
            io::Result::Ok(())
        })();
        drop(send);
        let mut all = Vec::new();
        for worker in pool {
            all.extend(worker.join().unwrap().map_err(|e| io::Error::other(format!("Wiktionary dump: {e}")))?);
        }
        read.map(|()| all)
    })
}

/// How early a headword is listed, 0 to 255.
fn rank(parts: &[Part], frequency: &HashMap<String, u32>) -> u8 {
    let head = &parts[0].head;
    let lower = head.to_lowercase();
    let count = frequency.get(&lower).copied().unwrap_or(0) as f32;
    let weight = parts.iter().map(|p| p.weight).sum::<u32>() as f32;
    let mut score = (count + 1.0).ln() * 10.0 + (weight + 1.0).ln() * 6.0;
    // The counts are lowercase, so "HE" and "Polish" borrow from "he" and
    // "polish"; and someone typing "abandon" wants it before "abandons".
    if *head != lower {
        score -= 15.0;
    }
    if parts.iter().all(|p| p.inflection) {
        score -= 25.0;
    }
    score.clamp(0.0, 255.0) as u8
}

fn assemble(parts: &[Part], thesaurus: &wordnet::Thesaurus, frequency: &HashMap<String, u32>, ranks: &HashMap<String, u8>) -> Record {
    let head = &parts[0].head;
    let several = parts.iter().any(|p| p.etymology != parts[0].etymology);
    let mut entry = String::new();
    let mut line = |kind: u8, text: &str| {
        entry.push(kind as char);
        entry.push_str(text);
        entry.push('\n');
    };

    let mut pron = "";
    for p in parts {
        if !p.pron.is_empty() && p.pron != pron {
            pron = &p.pron;
            pron.lines().for_each(|l| line(PRON, &l[1..]));
        }
        let etymology = if several { p.etymology.as_str() } else { "" };
        line(POS, &format!("{}\t{etymology}\t{}", p.pos, p.forms));
        p.senses.lines().for_each(|l| line(l.as_bytes()[0], &resolve(&l[1..], ranks)));
    }

    let mut groups: Vec<(String, String)> = Vec::new();
    let from_wiktionary = parts.iter().flat_map(|p| p.thesaurus.lines()).filter_map(|l| l[1..].split_once('\t'));
    from_wiktionary.for_each(|(meaning, words)| group(&mut groups, meaning, resolve(words, ranks)));
    for (meaning, words) in thesaurus.get(head).into_iter().flatten().take(8) {
        let words: Vec<String> = words.iter().take(24).map(|w| format!("{LINK}{w}{END}")).collect();
        group(&mut groups, meaning, resolve(&words.join(", "), ranks));
    }
    groups.iter().for_each(|(meaning, words)| line(THESAURUS, &format!("{meaning}\t{words}")));

    let mut told: Vec<&str> = Vec::new();
    for p in parts.iter().filter(|p| !p.origin.is_empty()) {
        if !told.contains(&p.origin.as_str()) {
            told.push(&p.origin);
            line(ORIGIN, &format!("{}\t{}", if several { &p.etymology } else { "" }, resolve(&p.origin, ranks)));
        }
    }

    // Keep the best-known related words, then put them back in order.
    let key = fold(head);
    let mut related: Vec<(&str, u8)> = parts
        .iter()
        .flat_map(|p| p.related.split(", "))
        .filter(|w| !w.is_empty())
        .map(|w| (w, fold(w.trim_matches([LINK, END]))))
        .filter(|(_, k)| *k != key)
        .filter_map(|(w, k)| Some((w, *ranks.get(&k)?)))
        .collect();
    related.sort_unstable_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    related.dedup();
    related.truncate(30);
    related.sort_unstable();
    if !related.is_empty() {
        line(RELATED, &related.iter().map(|w| w.0).collect::<Vec<_>>().join(", "));
    }

    Record { key, head: head.clone(), rank: rank(parts, frequency), entry }
}

/// Adds a group of synonyms unless the same words are already there. Between
/// two copies, the one that says which meaning it is for wins.
fn group(groups: &mut Vec<(String, String)>, meaning: &str, words: String) {
    match groups.iter_mut().find(|g| g.1 == words) {
        Some(same) if same.0.is_empty() => same.0 = meaning.to_owned(),
        Some(_) => {}
        None => groups.push((meaning.to_owned(), words)),
    }
}

/// Drops the markup of links that lead nowhere, keeping their text.
fn resolve(text: &str, ranks: &HashMap<String, u8>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(LINK) {
        let Some(len) = rest[start..].find(END) else { break };
        let link = &rest[start..start + len + 1];
        let inner = &link[1..len];
        let (shown, target) = inner.split_once(TO).unwrap_or((inner, inner));
        out.push_str(&rest[..start]);
        out.push_str(if ranks.contains_key(&fold(target)) { link } else { shown });
        rest = &rest[start + len + 1..];
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dead_links_become_plain_text() {
        let ranks = HashMap::from([("cat".to_owned(), 9)]);
        assert_eq!(resolve("\x01Cats\x03cat\x02 and \x01dogs\x03dog\x02.", &ranks), "\x01Cats\x03cat\x02 and dogs.");
    }

    #[test]
    fn repeated_synonym_groups_are_merged() {
        let mut groups = Vec::new();
        for (meaning, words) in [("", "a, b"), ("", "a, b"), ("a letter", "a, b"), ("", "c")] {
            group(&mut groups, meaning, words.to_owned());
        }
        assert_eq!(groups, [("a letter".into(), "a, b".into()), ("".into(), "c".into())]);
    }

    #[test]
    fn frequent_words_outrank_their_inflections() {
        let part = |head: &str, inflection| {
            let form = if inflection { r#","form_of":[{"word":"x"}]"# } else { "" };
            wiktionary::parse(format!(r#"{{"word":"{head}","pos":"verb","senses":[{{"glosses":["g"]{form}}}]}}"#).as_bytes(), 0).unwrap().unwrap()
        };
        let f = HashMap::from([("abandon".to_owned(), 9000), ("abandoned".to_owned(), 20000)]);
        assert!(rank(&[part("abandon", false)], &f) > rank(&[part("abandoned", true)], &f));
        assert!(rank(&[part("abandon", false)], &f) > rank(&[part("Abandon", false)], &f));
    }
}
