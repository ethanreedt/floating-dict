//! Search keys: what a headword looks like once case, accents and punctuation
//! stop mattering. The builder and the query field must fold identically, or
//! binary search breaks, so this is the only implementation.

/// Folds `s` to its search key: lowercase, unaccented, hyphens as spaces,
/// apostrophes and full stops dropped, whitespace collapsed.
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            'a'..='z' | '0'..='9' => out.push(c),
            'A'..='Z' => out.push(c.to_ascii_lowercase()),
            '\'' | '’' | '‘' | 'ʼ' | '.' => {}
            '\u{300}'..='\u{36f}' => {}
            '-' | '‐' | '‑' | '–' | '_' => push_space(&mut out),
            c if c.is_whitespace() => push_space(&mut out),
            c => c.to_lowercase().for_each(|c| match latin(c) {
                Some(s) => out.push_str(s),
                None if ('\u{300}'..='\u{36f}').contains(&c) => {}
                None => out.push(c),
            }),
        }
    }
    out.truncate(out.trim_end().len());
    // Punctuation-only headwords (".", "-", "'") still need a findable key.
    if out.is_empty() { s.trim().to_lowercase() } else { out }
}

fn push_space(out: &mut String) {
    if !out.is_empty() && !out.ends_with(' ') {
        out.push(' ');
    }
}

/// ASCII spelling of a lowercase accented Latin letter.
fn latin(c: char) -> Option<&'static str> {
    Some(match c {
        'à'..='å' | 'ā' | 'ă' | 'ą' | 'ǎ' | 'ạ' | 'ả' | 'ấ' | 'ầ' => "a",
        'æ' | 'ǣ' | 'ǽ' => "ae",
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
        'ď' | 'đ' | 'ð' | 'ḍ' => "d",
        'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' | 'ẹ' | 'ế' | 'ề' | 'ệ' => "e",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' | 'ǧ' => "g",
        'ĥ' | 'ħ' | 'ḥ' => "h",
        'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' | 'ǐ' | 'ị' => "i",
        'ĵ' => "j",
        'ķ' | 'ḳ' => "k",
        'ĺ' | 'ļ' | 'ľ' | 'ł' | 'ḷ' => "l",
        'ṃ' => "m",
        'ñ' | 'ń' | 'ņ' | 'ň' | 'ṇ' | 'ṅ' => "n",
        'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' | 'ǒ' | 'ơ' | 'ọ' | 'ố' | 'ồ' | 'ộ' => "o",
        'œ' => "oe",
        'ŕ' | 'ŗ' | 'ř' | 'ṛ' => "r",
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' | 'ṣ' | 'ſ' => "s",
        'ß' => "ss",
        'ţ' | 'ť' | 'ŧ' | 'ț' | 'ṭ' => "t",
        'þ' => "th",
        'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' | 'ǔ' | 'ư' | 'ụ' => "u",
        'ŵ' => "w",
        'ý' | 'ÿ' | 'ŷ' | 'ȳ' => "y",
        'ź' | 'ż' | 'ž' | 'ẓ' => "z",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::fold;

    #[test]
    fn folds_case_accents_and_punctuation() {
        for (head, key) in [
            ("Résumé", "resume"),
            ("naïve", "naive"),
            ("e\u{301}clair", "eclair"),
            ("Ice-cream", "ice cream"),
            ("  ice   cream ", "ice cream"),
            ("don't", "dont"),
            ("don’t", "dont"),
            ("e.g.", "eg"),
            ("-ary", "ary"),
            ("ÆON", "aeon"),
            ("Straße", "strasse"),
            ("İstanbul", "istanbul"),
        ] {
            assert_eq!(fold(head), key, "{head}");
        }
    }

    #[test]
    fn punctuation_headwords_keep_a_key() {
        assert_eq!(fold("."), ".");
        assert_eq!(fold("-"), "-");
        assert_eq!(fold(""), "");
    }

    #[test]
    fn folding_twice_changes_nothing() {
        for s in ["Résumé", "Ice-cream", "don't", "日本", "Ωmega", "-", "ß"] {
            assert_eq!(fold(&fold(s)), fold(s));
        }
    }
}
