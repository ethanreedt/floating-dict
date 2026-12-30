//! Turns IPA into a respelling anyone can read aloud: `/ˌsɛɹənˈdɪpɪti/` becomes
//! `ser|ən|'dip|i|tee`. Syllables are separated by `|`, words by a space; `'`
//! marks primary and `,` secondary stress. The window draws stress from those.
//!
//! Anything outside the English inventory returns `None`: no respelling is
//! better than a wrong one.

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// Short vowels, which hold on to a following consonant when stressed.
    Lax,
    Vowel,
    Cons,
}
use Kind::*;

type Sound = (&'static str, Kind, &'static str);

/// `(ipa, kind, respelling)`, longest first where one starts another.
const SOUNDS: &[Sound] = &[
    ("tʃ", Cons, "ch"), ("dʒ", Cons, "j"),
    ("eɪ", Vowel, "ay"), ("ɛɪ", Vowel, "ay"), ("aɪ", Vowel, "y"), ("ɑɪ", Vowel, "y"),
    ("ɔɪ", Vowel, "oy"), ("aʊ", Vowel, "ow"), ("oʊ", Vowel, "oh"), ("əʊ", Vowel, "oh"),
    ("ɛə", Vowel, "air"), ("eə", Vowel, "air"), ("ɪə", Vowel, "eer"), ("ʊə", Vowel, "oor"),
    ("ɪ", Lax, "i"), ("ɛ", Lax, "e"), ("e", Lax, "e"), ("æ", Lax, "a"), ("ʌ", Lax, "u"),
    ("ʊ", Lax, "uu"), ("ɒ", Lax, "o"), ("ɐ", Lax, "u"), ("ɨ", Lax, "i"),
    ("i", Vowel, "ee"), ("a", Vowel, "ah"), ("ɑ", Vowel, "ah"), ("ɔ", Vowel, "aw"),
    ("u", Vowel, "oo"), ("ʉ", Vowel, "oo"), ("o", Vowel, "oh"), ("ə", Vowel, "ə"),
    ("ɚ", Vowel, "ər"), ("ɝ", Vowel, "ur"), ("ɜ", Vowel, "ur"),
    ("p", Cons, "p"), ("b", Cons, "b"), ("t", Cons, "t"), ("d", Cons, "d"), ("k", Cons, "k"),
    ("ɡ", Cons, "g"), ("g", Cons, "g"), ("f", Cons, "f"), ("v", Cons, "v"), ("θ", Cons, "th"),
    ("ð", Cons, "dh"), ("s", Cons, "s"), ("z", Cons, "z"), ("ʃ", Cons, "sh"), ("ʒ", Cons, "zh"),
    ("h", Cons, "h"), ("m", Cons, "m"), ("n", Cons, "n"), ("ŋ", Cons, "ng"), ("l", Cons, "l"),
    ("ɫ", Cons, "l"), ("ɹ", Cons, "r"), ("r", Cons, "r"), ("w", Cons, "w"), ("ʍ", Cons, "hw"),
    ("j", Cons, "y"), ("x", Cons, "kh"), ("ɾ", Cons, "d"),
];

/// Consonant pairs and triples that can begin an English syllable.
const ONSETS: &[&str] = &[
    "p l", "b l", "k l", "g l", "f l", "s l", "p r", "b r", "t r", "d r", "k r", "g r", "f r",
    "th r", "sh r", "t w", "d w", "k w", "s w", "g w", "th w", "s p", "s t", "s k", "s m", "s n",
    "p y", "b y", "k y", "f y", "m y", "v y", "h y", "s p l", "s p r", "s t r", "s k r", "s k w",
];

#[derive(Default)]
struct Syllable {
    stress: Option<char>,
    sounds: Vec<Sound>,
}

pub fn respell(ipa: &str) -> Option<String> {
    let body = ipa.trim().trim_matches(['/', '[', ']']);
    let words: Vec<Vec<Syllable>> = body.split_whitespace().map(syllables).collect::<Option<_>>()?;
    let count: usize = words.iter().map(Vec::len).sum();
    let spelled = |w: &Vec<Syllable>| w.iter().map(|s| spell(s, count > 1)).collect::<Vec<_>>().join("|");
    (1..=12).contains(&count).then(|| words.iter().map(spelled).collect::<Vec<_>>().join(" "))
}

fn syllables(word: &str) -> Option<Vec<Syllable>> {
    let mut out = Vec::new();
    chunks(word)?.into_iter().for_each(|chunk| split(chunk, &mut out));
    // Transcribers write ˈɹɛ.və, but "re-və" would be read "ree". English
    // short vowels are only heard as short when a consonant closes them.
    for i in 1..out.len() {
        let (left, right) = out.split_at_mut(i);
        let (a, b) = (&mut left[i - 1], &mut right[0]);
        let open = a.stress.is_some() && a.sounds.last().is_some_and(|s| s.1 == Lax);
        if open && b.stress.is_none() && b.sounds.len() > 1 && b.sounds[0].1 == Cons {
            a.sounds.push(b.sounds.remove(0));
        }
    }
    Some(out)
}

/// Cuts at the stress marks and dots the transcription already contains.
fn chunks(ipa: &str) -> Option<Vec<Syllable>> {
    let mut chunks = vec![Syllable::default()];
    let mut rest = ipa;
    while let Some(c) = rest.chars().next() {
        let step = c.len_utf8();
        let sounds = &mut chunks.last_mut().unwrap().sounds;
        match c {
            'ˈ' | 'ˌ' | '.' | '-' => {
                let stress = match c { 'ˈ' => Some('\''), 'ˌ' => Some(','), _ => None };
                if sounds.is_empty() {
                    chunks.last_mut().unwrap().stress = stress;
                } else {
                    chunks.push(Syllable { stress, ..Default::default() });
                }
            }
            // An optional r is worth keeping, other optional sounds are not.
            '(' => {
                let end = rest.find(')')?;
                if matches!(&rest[1..end], "ɹ" | "r") {
                    sounds.push(("ɹ", Cons, "r"));
                }
                rest = &rest[end..];
                continue;
            }
            // A syllabic consonant (n̩) hides a schwa.
            '\u{329}' | '\u{30d}' => {
                let at = sounds.len().checked_sub(1)?;
                sounds.insert(at, ("ə", Vowel, "ə"));
            }
            ')' | 'ː' | 'ˑ' | '‿' | 'ʰ' | 'ʲ' | 'ʷ' | 'ˠ' | 'ʔ' | '\u{300}'..='\u{36f}' => {}
            _ => {
                // Look through tie bars and off-glide marks so t͡ʃ matches tʃ.
                let (sound, used) = SOUNDS.iter().find_map(|s| Some((*s, matches(rest, s.0)?)))?;
                sounds.push(sound);
                rest = &rest[used..];
                continue;
            }
        }
        rest = &rest[step..];
    }
    chunks.retain(|c| !c.sounds.is_empty());
    Some(chunks)
}

/// Bytes of `text` used if it starts with `ipa`, ignoring tie bars.
fn matches(text: &str, ipa: &str) -> Option<usize> {
    let mut want = ipa.chars().peekable();
    for (at, c) in text.char_indices() {
        match want.peek() {
            None => return Some(at),
            Some(&w) if w == c => drop(want.next()),
            Some(_) if c == '\u{361}' || c == '\u{35c}' => {}
            Some(_) => return None,
        }
    }
    want.peek().is_none().then_some(text.len())
}

/// Splits a chunk holding several vowels, giving each following syllable the
/// longest beginning English allows.
fn split(chunk: Syllable, out: &mut Vec<Syllable>) {
    let s = &chunk.sounds;
    let vowels: Vec<usize> = (0..s.len()).filter(|&i| s[i].1 != Cons).collect();
    if vowels.is_empty() {
        // Stray consonants join a neighbour instead of standing alone.
        if let Some(last) = out.last_mut() {
            last.sounds.extend(chunk.sounds);
        } else {
            out.push(chunk);
        }
        return;
    }
    let mut from = 0;
    let mut stress = chunk.stress;
    for pair in vowels.windows(2) {
        let (v, next) = (pair[0], pair[1]);
        let cluster = &s[v + 1..next];
        let mut coda = (0..=cluster.len()).find(|&n| can_begin(&cluster[n..])).unwrap_or(cluster.len());
        let holds = stress.is_some() && (s[v].1 == Lax || cluster.first().is_some_and(|c| c.2 == "r"));
        if coda == 0 && holds && !cluster.is_empty() {
            coda = 1;
        }
        let end = v + 1 + coda;
        out.push(Syllable { stress, sounds: s[from..end].to_vec() });
        (from, stress) = (end, None);
    }
    out.push(Syllable { stress, sounds: s[from..].to_vec() });
}

fn can_begin(cluster: &[Sound]) -> bool {
    match cluster {
        [] => true,
        [one] => one.2 != "ng",
        many => ONSETS.contains(&many.iter().map(|s| s.2).collect::<Vec<_>>().join(" ").as_str()),
    }
}

fn spell(s: &Syllable, stressed: bool) -> String {
    let mut out = String::new();
    if stressed {
        out.extend(s.stress);
    }
    let mut sounds = s.sounds.iter().peekable();
    let mut first = true;
    while let Some(&(_, kind, text)) = sounds.next() {
        let before_r = kind != Cons && sounds.peek().is_some_and(|n| n.2 == "r");
        out.push_str(match text {
            "y" if kind != Cons && first => "eye",
            "e" if before_r => "ai",
            "i" | "ee" if before_r => "ee",
            "ah" if before_r => "a",
            "aw" | "oh" if before_r => "o",
            "uu" | "oo" if before_r => "oo",
            text => text,
        });
        // These spellings already end in the r that follows.
        if before_r && text.ends_with('r') {
            sounds.next();
        }
        first = false;
    }
    // "eyes" would read as eyes, not ice.
    if let [.., (_, Lax | Vowel, _), (_, Cons, "s")] = s.sounds[..] {
        out.push('s');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::respell;

    #[test]
    fn respells_common_words() {
        for (ipa, want) in [
            ("/ˈdɪkʃəˌnɛɹi/", "'dik|shə|,nair|ee"),
            ("/ˌsɛɹənˈdɪpɪti/", ",sair|ən|'dip|i|tee"),
            ("/ˌsɛ.ɹənˈdɪp.ɪ.ti/", ",sair|ən|'dip|i|tee"),
            ("/ˈɹɛ.və.li/", "'rev|ə|lee"),
            ("/ˈfoʊ.kəs/", "'foh|kəss"),
            ("/kæt/", "kat"),
            ("/ˈkæt/", "kat"),
            ("/fɹiː/", "free"),
            ("/ˈwɔtɚ/", "'waw|tər"),
            ("/ˈbʌtn̩/", "'but|ən"),
            ("/t͡ʃɜːt͡ʃ/", "church"),
            ("/ˈaɪlənd/", "'eye|lənd"),
            ("/ɪkˈstɹiːm/", "ik|'streem"),
            ("/ˈbɜː(ɹ)d/", "burd"),
            ("/ˈaɪs ˌkɹiːm/", "'eyess ,kreem"),
        ] {
            assert_eq!(respell(ipa).as_deref(), Some(want), "{ipa}");
        }
    }

    #[test]
    fn gives_up_on_sounds_it_does_not_know() {
        assert_eq!(respell("/ʁaɪ̯nǃ/"), None);
        assert_eq!(respell("//"), None);
    }
}
