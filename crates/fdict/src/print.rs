//! `fdict --print word`: the entry as plain text, for terminals and scripts.

use fdict_core::markup::*;
use std::fmt::Write;

pub fn text(head: &str, lines: &[&str]) -> String {
    let plain = |s: &str| Rich::parse(&s.replace(LABEL, "(").replace(UNLABEL, ")")).text;
    let mut out = format!("{head}\n");
    let mut last = 0;
    for line in lines {
        let (kind, rest) = (line.as_bytes()[0], &line[1..]);
        let mut f = rest.split('\t');
        let mut field = || f.next().unwrap_or("");
        let title = match kind {
            THESAURUS => "\nsynonyms\n",
            ORIGIN => "\norigin\n",
            RELATED => "\nrelated\n",
            _ => "",
        };
        if kind != last {
            out.push_str(title);
        }
        last = kind;
        let _ = match kind {
            PRON => {
                let (ipa, accent, respelling) = (field(), field(), field());
                let said: Vec<String> = respelling.split(' ').map(|w| {
                    let loud = |s: &str| s.strip_prefix('\'').map_or(s.trim_start_matches(',').to_owned(), str::to_uppercase);
                    w.split('|').map(loud).collect::<Vec<_>>().join("-")
                }).collect();
                writeln!(out, "{}", [&said.join(" "), ipa, accent].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join("  "))
            }
            POS => {
                let (name, etymology, forms) = (field(), field(), field());
                let gap = if forms.is_empty() { "" } else { "  " };
                let number = if etymology.is_empty() { String::new() } else { format!(" ({etymology})") };
                writeln!(out, "\n{name}{number}{gap}{forms}")
            }
            b'1'..=b'3' => {
                let indent = "   ".repeat((kind - b'0') as usize);
                writeln!(out, "{indent}{}. {}", field(), plain(field()))
            }
            EXAMPLE => writeln!(out, "      “{}”", plain(rest)),
            SYN => writeln!(out, "      ≈ {}", plain(rest)),
            ANT => writeln!(out, "      ≠ {}", plain(rest)),
            THESAURUS => {
                let (meaning, words) = (field(), plain(field()));
                if meaning.is_empty() { writeln!(out, "   {words}") } else { writeln!(out, "   {words}  ({meaning})") }
            }
            ORIGIN => {
                let number = field();
                let gap = if number.is_empty() { "" } else { ". " };
                writeln!(out, "   {number}{gap}{}", plain(field()))
            }
            MAIN => writeln!(out, "\n{rest}"),
            _ => writeln!(out, "   {}", plain(rest)),
        };
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn prints_an_entry_as_plain_text() {
        let entry = "P/kæt/\t\t'kat|ee\nHnoun\t1\tcats\n11\t\x04archaic\x05 A \x01beast\x03animal\x02.\nXa cat\nT\t\x01kitty\x02\nE1\tLatin\n";
        assert_eq!(
            super::text("cat", &entry.lines().collect::<Vec<_>>()),
            "cat\nKAT-ee  /kæt/\n\nnoun (1)  cats\n   1. (archaic) A beast.\n      “a cat”\n\nsynonyms\n   kitty\n\norigin\n   1. Latin\n"
        );
    }
}
