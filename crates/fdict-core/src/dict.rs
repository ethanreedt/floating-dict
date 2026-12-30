//! The dictionary file: one memory-mapped, read-only blob.
//!
//! ```text
//! header   32 B   magic, record count, strings offset, entries offset
//! records  16 B × n, sorted by (key, headword)
//! strings  key bytes, then headword bytes unless identical to the key
//! entries  markup text
//! ```
//! All integers are little-endian. Nothing is parsed at open, so startup cost
//! does not depend on dictionary size, and every read is bounds-checked, so a
//! damaged file can panic but never read out of bounds.

use crate::{fold, markup::MAIN};
use std::{cmp::Reverse, fs::File, io, path::Path, thread};

const MAGIC: &[u8; 8] = b"FDICT\0\0\x01";
const HEADER: usize = 32;
const RECORD: usize = 16;

pub struct Dict {
    map: memmap2::Mmap,
    len: usize,
    strings: usize,
    entries: usize,
}

/// One headword on its way into a file. See [`write`].
pub struct Record {
    pub key: String,
    pub head: String,
    /// Higher is listed first.
    pub rank: u8,
    pub entry: String,
}

struct Raw {
    string: usize,
    key_len: usize,
    head_len: usize,
    rank: u8,
    entry: usize,
    entry_len: usize,
}

impl Dict {
    pub fn open(path: &Path) -> io::Result<Dict> {
        let file = File::open(path)?;
        // SAFETY: fdict-build replaces dictionaries by rename and never writes
        // to one in place, so the mapped bytes do not change underneath us.
        let map = unsafe { memmap2::Mmap::map(&file)? };
        let bad = |why| io::Error::new(io::ErrorKind::InvalidData, why);
        if map.len() < HEADER || &map[..8] != MAGIC {
            return Err(bad("not an fdict dictionary, or built by another version"));
        }
        let word = |at: usize| u64::from_le_bytes(map[at..at + 8].try_into().unwrap()) as usize;
        let (len, strings, entries) = (word(8), word(16), word(24));
        if len.checked_mul(RECORD).and_then(|n| n.checked_add(HEADER)) != Some(strings)
            || strings > entries
            || entries > map.len()
        {
            return Err(bad("dictionary file is damaged"));
        }
        Ok(Dict { map, len, strings, entries })
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn raw(&self, i: usize) -> Raw {
        let r = &self.map[HEADER + i * RECORD..][..RECORD];
        let u = |at: usize| u32::from_le_bytes(r[at..at + 4].try_into().unwrap()) as usize;
        Raw {
            string: self.strings + u(0),
            key_len: r[4] as usize,
            head_len: r[5] as usize,
            rank: r[6],
            entry: self.entries + u(8),
            entry_len: u(12),
        }
    }

    fn str(&self, at: usize, len: usize) -> &str {
        std::str::from_utf8(&self.map[at..at + len]).unwrap_or("")
    }

    pub fn key(&self, i: usize) -> &[u8] {
        let r = self.raw(i);
        &self.map[r.string..r.string + r.key_len]
    }

    pub fn head(&self, i: usize) -> &str {
        let r = self.raw(i);
        match r.head_len {
            0 => self.str(r.string, r.key_len),
            n => self.str(r.string + r.key_len, n),
        }
    }

    pub fn entry(&self, i: usize) -> &str {
        let r = self.raw(i);
        self.str(r.entry, r.entry_len)
    }

    /// The lines of an entry. If it only points to other words, theirs follow,
    /// each after a [`MAIN`] line.
    pub fn lines(&self, i: usize) -> Vec<&str> {
        let mut lines: Vec<&str> = Vec::new();
        for line in self.entry(i).lines().filter(|l| !l.is_empty()) {
            lines.push(line);
            if line.as_bytes()[0] == MAIN
                && let Some(main) = self.find(&line[1..])
            {
                lines.extend(self.entry(main).lines().filter(|l| !l.is_empty() && l.as_bytes()[0] != MAIN));
            }
        }
        lines
    }

    /// First record in `from..` whose key fails `before`.
    fn bound(&self, from: usize, before: impl Fn(&[u8]) -> bool) -> usize {
        let (mut lo, mut hi) = (from, self.len);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if before(self.key(mid)) { lo = mid + 1 } else { hi = mid }
        }
        lo
    }

    /// The record for `word`: an exact headword if there is one, otherwise the
    /// most common headword that differs only in case, accents or hyphens.
    pub fn find(&self, word: &str) -> Option<usize> {
        let key = fold(word);
        let lo = self.bound(0, |k| k < key.as_bytes());
        (lo..self.len)
            .take_while(|&i| self.key(i) == key.as_bytes())
            .max_by_key(|&i| (self.head(i) == word, self.raw(i).rank))
    }

    /// Up to `limit` headwords starting with `query`, exact matches first, then
    /// by how common they are. With no such headword, returns near-misses and
    /// `false`.
    pub fn search(&self, query: &str, limit: usize) -> (Vec<usize>, bool) {
        let key = fold(query);
        let key = key.as_bytes();
        if key.is_empty() {
            return (Vec::new(), true);
        }
        let lo = self.bound(0, |k| k < key);
        let hi = self.bound(lo, |k| k.starts_with(key));
        if lo == hi {
            return (self.near(key, limit), false);
        }
        let query = query.trim();
        let best = top(limit, (lo..hi).map(|i| {
            let r = self.raw(i);
            let exact = r.key_len == key.len();
            ((Reverse(exact), Reverse(exact && self.head(i) == query), Reverse(r.rank), r.key_len), i)
        }));
        (best.into_iter().map(|(_, i)| i).collect(), true)
    }

    /// Headwords within two edits of `key`. The only search that has to look
    /// at every word, so it is shared between a few threads.
    fn near(&self, key: &[u8], limit: usize) -> Vec<usize> {
        const THREADS: usize = 4;
        let max = if key.len() < 5 { 1 } else { 2 };
        let want = letters(key);
        let score = |i: usize| {
            let r = self.raw(i);
            if r.key_len.abs_diff(key.len()) > max {
                return None;
            }
            let k = &self.map[r.string..r.string + r.key_len];
            // One edit changes at most two letters of the set, so this rejects
            // nearly every word without computing a distance.
            if (letters(k) ^ want).count_ones() > 2 * max as u32 {
                return None;
            }
            Some(((distance(key, k, max)?, Reverse(r.rank)), i))
        };
        let share = self.len.div_ceil(THREADS);
        let found: Vec<_> = thread::scope(|s| {
            let work: Vec<_> = (0..THREADS)
                .map(|t| s.spawn(move || top(limit, (t * share..self.len.min((t + 1) * share)).filter_map(score))))
                .collect();
            work.into_iter().flat_map(|w| w.join().unwrap()).collect()
        });
        top(limit, found.into_iter()).into_iter().map(|(_, i)| i).collect()
    }
}

/// The `limit` smallest items, in order.
fn top<K: Ord>(limit: usize, items: impl Iterator<Item = (K, usize)>) -> Vec<(K, usize)> {
    let mut best: Vec<(K, usize)> = Vec::with_capacity(limit + 1);
    for item in items {
        if best.len() == limit && best.last().is_some_and(|worst| *worst <= item) {
            continue;
        }
        let at = best.partition_point(|b| *b < item);
        best.insert(at, item);
        best.truncate(limit);
    }
    best
}

/// Which letters occur in `s`, as a bit set.
fn letters(s: &[u8]) -> u32 {
    s.iter().fold(0, |set, b| set | 1 << (b & 31))
}

/// Edit distance, counting a swap of neighbours as one edit. `None` above `max`.
fn distance(a: &[u8], b: &[u8], max: usize) -> Option<usize> {
    const N: usize = 48;
    if a.len() >= N || b.len() >= N {
        return None;
    }
    let mut rows = [[0usize; N]; 3];
    for (j, cell) in rows[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=a.len() {
        let (cur, prev, prev2) = (i % 3, (i + 2) % 3, (i + 1) % 3);
        rows[cur][0] = i;
        let mut least = i;
        for j in 1..=b.len() {
            let mut d = (rows[prev][j - 1] + usize::from(a[i - 1] != b[j - 1]))
                .min(rows[prev][j] + 1)
                .min(rows[cur][j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d = d.min(rows[prev2][j - 2] + 1);
            }
            rows[cur][j] = d;
            least = least.min(d);
        }
        if least > max {
            return None;
        }
    }
    Some(rows[a.len() % 3][b.len()]).filter(|&d| d <= max)
}

/// Writes `records` as a dictionary file. Sorts them first.
pub fn write(out: &mut impl io::Write, records: &mut [Record]) -> io::Result<()> {
    records.sort_unstable_by(|a, b| (&a.key, &a.head).cmp(&(&b.key, &b.head)));
    let head_of = |r: &Record| if r.head == r.key { 0 } else { r.head.len() };
    let strings_at = HEADER + records.len() * RECORD;
    let strings_len: usize = records.iter().map(|r| r.key.len() + head_of(r)).sum();

    out.write_all(MAGIC)?;
    for n in [records.len(), strings_at, strings_at + strings_len] {
        out.write_all(&(n as u64).to_le_bytes())?;
    }
    let too_big = |_| io::Error::other("dictionary exceeds the 4 GiB format limit");
    let (mut string, mut entry) = (0usize, 0usize);
    for r in records.iter() {
        let short = |n: usize| u8::try_from(n).map_err(|_| io::Error::other(format!("headword too long: {}", r.head)));
        out.write_all(&u32::try_from(string).map_err(too_big)?.to_le_bytes())?;
        out.write_all(&[short(r.key.len())?, short(head_of(r))?, r.rank, 0])?;
        out.write_all(&u32::try_from(entry).map_err(too_big)?.to_le_bytes())?;
        out.write_all(&u32::try_from(r.entry.len()).map_err(too_big)?.to_le_bytes())?;
        string += r.key.len() + head_of(r);
        entry += r.entry.len();
    }
    for r in records.iter() {
        out.write_all(r.key.as_bytes())?;
        out.write_all(&r.head.as_bytes()[..head_of(r)])?;
    }
    records.iter().try_for_each(|r| out.write_all(r.entry.as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dict(name: &str, words: &[(&str, u8)]) -> Dict {
        let mut records: Vec<Record> = words
            .iter()
            .map(|&(w, rank)| Record { key: fold(w), head: w.into(), rank, entry: format!("Hnoun\t\t\n1\t1\t{w}\n") })
            .collect();
        let path = std::env::temp_dir().join(format!("fdict-test-{}-{name}", std::process::id()));
        write(&mut File::create(&path).unwrap(), &mut records).unwrap();
        let d = Dict::open(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        d
    }

    fn heads<'a>(d: &'a Dict, q: &str) -> Vec<&'a str> {
        d.search(q, 10).0.into_iter().map(|i| d.head(i)).collect()
    }

    #[test]
    fn exact_match_leads_then_common_words() {
        let d = dict("rank", &[("hel", 1), ("hello", 90), ("help", 99), ("helot", 5), ("zebra", 50)]);
        assert_eq!(heads(&d, "hel"), ["hel", "help", "hello", "helot"]);
        assert_eq!(heads(&d, "HELL"), ["hello"]);
    }

    #[test]
    fn same_key_prefers_the_spelling_typed() {
        let d = dict("case", &[("polish", 50), ("Polish", 60), ("résumé", 20), ("resume", 40)]);
        assert_eq!(heads(&d, "polish"), ["polish", "Polish"]);
        assert_eq!(heads(&d, "Polish"), ["Polish", "polish"]);
        assert_eq!(d.head(d.find("résumé").unwrap()), "résumé");
        assert_eq!(d.head(d.find("RESUME").unwrap()), "resume");
        assert!(d.find("resum").is_none());
    }

    #[test]
    fn typos_find_the_nearest_word() {
        let d = dict("typo", &[("receive", 80), ("deceive", 30), ("phone", 90), ("banana", 70)]);
        let (hits, matched) = d.search("recieve", 5);
        assert!(!matched);
        assert_eq!(d.head(hits[0]), "receive");
        assert_eq!(heads(&d, "xqzzkw"), [""; 0]);
    }

    #[test]
    fn entries_round_trip() {
        let d = dict("trip", &[("naïve", 1), ("ice-cream", 1)]);
        assert_eq!(d.entry(d.find("naive").unwrap()), "Hnoun\t\t\n1\t1\tnaïve\n");
        assert_eq!(d.entry(d.find("ice cream").unwrap()), "Hnoun\t\t\n1\t1\tice-cream\n");
    }

    #[test]
    fn rejects_files_that_are_not_dictionaries() {
        let path = std::env::temp_dir().join(format!("fdict-test-{}-bad", std::process::id()));
        for bytes in [&b""[..], b"hello", &[0; 64], &[MAGIC.as_slice(), &[0xff; 24]].concat()] {
            std::fs::write(&path, bytes).unwrap();
            assert!(Dict::open(&path).is_err());
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn distance_counts_swaps_once() {
        assert_eq!(distance(b"recieve", b"receive", 2), Some(1));
        assert_eq!(distance(b"kitten", b"sitting", 3), Some(3));
        assert_eq!(distance(b"kitten", b"sitting", 2), None);
    }
}
