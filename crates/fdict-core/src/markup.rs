//! Entry markup. An entry is a list of lines; the first byte of a line is its
//! kind, and tabs separate fields. Inside text, control bytes mark links and
//! usage labels. It is UTF-8 you can read with `fdict --raw word`.

/// Pronunciation: `ipa \t accent \t respelling`.
pub const PRON: u8 = b'P';
/// Part of speech: `name \t etymology number or empty \t inflected forms`.
pub const POS: u8 = b'H';
/// Senses, nested up to three deep: `number \t text`.
pub const SENSE: [u8; 3] = *b"123";
pub const EXAMPLE: u8 = b'X';
/// Synonyms and antonyms that belong to the sense above.
pub const SYN: u8 = b'Y';
pub const ANT: u8 = b'A';
/// Thesaurus group: `meaning \t words`.
pub const THESAURUS: u8 = b'T';
/// Origin: `etymology number or empty \t text`.
pub const ORIGIN: u8 = b'E';
/// Related and derived words.
pub const RELATED: u8 = b'R';
/// In an entry that only points to another, such as "plural of cat": the word
/// whose entry belongs after it.
pub const MAIN: u8 = b'M';

/// `LINK text END` or `LINK text TO target END`.
pub const LINK: char = '\x01';
pub const END: char = '\x02';
pub const TO: char = '\x03';
/// `LABEL text UNLABEL`: usage labels such as "archaic".
pub const LABEL: char = '\x04';
pub const UNLABEL: char = '\x05';
/// `ITALIC text UPRIGHT`: words of other languages.
pub const ITALIC: char = '\x06';
pub const UPRIGHT: char = '\x07';

/// Text with its markup taken out and turned into byte ranges.
#[derive(Default, Debug, PartialEq)]
pub struct Rich {
    pub text: String,
    /// `(start, end, target)`
    pub links: Vec<(usize, usize, String)>,
    pub labels: Vec<(usize, usize)>,
    pub italics: Vec<(usize, usize)>,
}

impl Rich {
    pub fn parse(src: &str) -> Rich {
        let mut r = Rich::default();
        r.push(src);
        r
    }

    /// Appends marked-up text.
    pub fn push(&mut self, src: &str) {
        let mut start = 0;
        let mut target: Option<String> = None;
        for c in src.chars() {
            match c {
                LINK | LABEL | ITALIC => (start, target) = (self.text.len(), None),
                TO => target = Some(String::new()),
                END => {
                    let t = target.take().unwrap_or_else(|| self.text[start..].to_owned());
                    self.links.push((start, self.text.len(), t));
                }
                UNLABEL => self.labels.push((start, self.text.len())),
                UPRIGHT => self.italics.push((start, self.text.len())),
                c => target.as_mut().unwrap_or(&mut self.text).push(c),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_links_and_labels() {
        let r = Rich::parse("\x04archaic\x05 a \x01house\x02 of \x01cats\x03cat\x02.");
        assert_eq!(r.text, "archaic a house of cats.");
        assert_eq!(r.labels, [(0, 7)]);
        assert_eq!(r.links, [(10, 15, "house".into()), (19, 23, "cat".into())]);
    }
}
