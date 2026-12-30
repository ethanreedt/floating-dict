//! The query field: a line of text and a caret.

#[derive(Default)]
pub struct Field {
    pub text: String,
    /// Byte offset of the caret.
    pub caret: usize,
    /// The text was put here by navigation. It shows as selected, and typing
    /// replaces it.
    pub selected: bool,
}

impl Field {
    pub fn set(&mut self, text: &str, selected: bool) {
        *self = Field { text: text.to_owned(), caret: text.len(), selected };
    }

    pub fn insert(&mut self, s: &str) {
        if std::mem::take(&mut self.selected) {
            self.set("", false);
        }
        self.text.insert_str(self.caret, s);
        self.caret += s.len();
    }

    /// Deletes back to the previous letter, or word if `word`.
    pub fn backspace(&mut self, word: bool) {
        if std::mem::take(&mut self.selected) {
            return self.set("", false);
        }
        let to = if word { self.word_start() } else { self.before() };
        self.text.replace_range(to..self.caret, "");
        self.caret = to;
    }

    pub fn delete(&mut self) {
        if std::mem::take(&mut self.selected) {
            return self.set("", false);
        }
        self.text.replace_range(self.caret..self.after(), "");
    }

    pub fn left(&mut self, word: bool) {
        self.selected = false;
        self.caret = if word { self.word_start() } else { self.before() };
    }

    pub fn right(&mut self) {
        self.selected = false;
        self.caret = self.after();
    }

    pub fn home(&mut self) {
        (self.selected, self.caret) = (false, 0);
    }

    pub fn end(&mut self) {
        (self.selected, self.caret) = (false, self.text.len());
    }

    fn before(&self) -> usize {
        self.text[..self.caret].char_indices().next_back().map_or(0, |(i, _)| i)
    }

    fn after(&self) -> usize {
        self.text[self.caret..].chars().next().map_or(self.caret, |c| self.caret + c.len_utf8())
    }

    fn word_start(&self) -> usize {
        self.text[..self.caret].trim_end().rfind(' ').map_or(0, |i| i + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::Field;

    #[test]
    fn edits_at_the_caret_by_character() {
        let mut f = Field::default();
        f.insert("née");
        f.left(false);
        f.left(false);
        f.backspace(false);
        assert_eq!((f.text.as_str(), f.caret), ("ée", 0));
        f.delete();
        assert_eq!(f.text, "e");
    }

    #[test]
    fn deletes_whole_words() {
        let mut f = Field::default();
        f.insert("ice cream ");
        f.backspace(true);
        assert_eq!(f.text, "ice ");
        f.backspace(true);
        assert_eq!(f.text, "");
    }

    #[test]
    fn typing_replaces_a_selected_word() {
        let mut f = Field::default();
        f.set("cat", true);
        f.insert("d");
        assert_eq!((f.text.as_str(), f.caret, f.selected), ("d", 1, false));
        f.set("cat", true);
        f.end();
        f.insert("s");
        assert_eq!(f.text, "cats");
    }
}
