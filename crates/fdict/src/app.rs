//! What the app does with input: searching, following links, going back.
//! No Wayland in here, so tests can drive it directly.

use crate::{
    config::{Config, MIN_SIZE},
    field::Field,
    view::{ARROW, Areas, CHOICES, Entry, Frame, HEADER, PAD, Section, Ui},
};
use fdict_core::{Dict, markup::*};

/// How many matches a search returns.
const MATCHES: usize = 20;

pub const NO_DICTIONARY: &str = "\
There is no dictionary installed yet. In the fdict source folder, run:

make data";

/// A key press, stripped of toolkit types.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key<'a> {
    Escape,
    Enter,
    Tab,
    BackTab,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Backspace,
    Delete,
    Text(&'a str),
}

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Nothing,
    Redraw,
    /// The press was on empty space at the top: move the window.
    Drag,
    Quit,
}
use Outcome::*;

struct Visit {
    word: String,
    scroll: f64,
}

pub struct App {
    dict: Option<&'static Dict>,
    ui: Ui,
    size: (f64, f64),
    pub edge: bool,
    field: Field,
    hits: Vec<usize>,
    chosen: usize,
    entry: Option<Entry>,
    scroll: f64,
    /// The link under the pointer or picked with Tab.
    pub active: Option<(usize, usize)>,
    /// It is under the pointer. Only then is it explained.
    hovered: bool,
    /// The pointer is over the window.
    inside: bool,
    /// It is on the arrow back.
    on_arrow: bool,
    /// What that link means, once the pointer has rested on it.
    note: Option<String>,
    back: Vec<Visit>,
    forward: Vec<Visit>,
}

impl App {
    pub fn new(dict: Option<&'static Dict>, config: Config) -> App {
        App {
            dict,
            size: (config.width as f64, config.height as f64),
            ui: Ui::new(config),
            edge: false,
            field: Field::default(),
            hits: Vec::new(),
            chosen: 0,
            entry: None,
            scroll: 0.0,
            active: None,
            hovered: false,
            note: None,
            inside: false,
            on_arrow: false,
            back: Vec::new(),
            forward: Vec::new(),
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        // A tile can be smaller than we asked for. Its edge then crops the page.
        self.size = (width.max(MIN_SIZE.0) as f64, height.max(MIN_SIZE.1) as f64);
        let scroll = self.scroll;
        self.choose(self.chosen);
        self.scroll_to(scroll);
    }

    fn areas(&self) -> Areas {
        let choices = if self.choices().is_empty() { 0.0 } else { CHOICES };
        Areas { width: self.size.0, height: self.size.1, top: HEADER + choices }
    }

    /// The matches after the one on show, while they matter: once a word has
    /// been settled on, the page is all entry.
    fn choices(&self) -> Vec<&'static str> {
        let browsing = !self.field.selected || self.chosen > 0;
        let rest = self.hits.get(self.chosen + 1..).filter(|_| browsing).unwrap_or_default();
        self.dict.map(|d| rest.iter().map(|&i| d.head(i)).collect()).unwrap_or_default()
    }

    /// The headword on show.
    pub fn word(&self) -> Option<&'static str> {
        Some(self.dict?.head(*self.hits.get(self.chosen)?))
    }

    fn search(&mut self) {
        (self.hits, _) = self.dict.map(|d| d.search(&self.field.text, MATCHES)).unwrap_or_default();
        self.choose(0);
    }

    fn choose(&mut self, i: usize) {
        self.chosen = i.min(self.hits.len().saturating_sub(1));
        self.scroll = 0.0;
        self.point_at(None);
        let width = self.areas().text();
        self.entry = self.dict.zip(self.hits.get(self.chosen)).map(|(d, &hit)| Entry::new(d.lines(hit), width));
    }

    fn go(&mut self, word: &str) {
        self.field.set(word, true);
        self.search();
    }

    fn here(&self) -> Option<Visit> {
        Some(Visit { word: self.word()?.to_owned(), scroll: self.scroll })
    }

    /// Looks up `word`, remembering where we were.
    pub fn visit(&mut self, word: &str) {
        self.back.extend(self.here());
        self.forward.clear();
        self.go(word);
    }

    /// What to look up when `text` is highlighted: as many of its first words
    /// as make an entry, or the first word alone. Empty if there are none, or
    /// so many that the text was hardly highlighted to look it up.
    pub fn pick(&self, text: &str) -> String {
        const LONGEST: usize = 6;
        let text = text.replace('\u{ad}', "");
        let words: Vec<&str> = text.split_whitespace().take(LONGEST + 1).collect();
        if words.len() > LONGEST {
            return String::new();
        }
        let bare = |s: &str| s.trim_matches(|c: char| !c.is_alphanumeric()).to_owned();
        let entry = |s: &str| self.dict.and_then(|d| Some(d.head(d.find(s)?).to_owned()));
        let mut starts = (1..=words.len()).rev().map(|n| words[..n].join(" "));
        starts.find_map(|s| entry(&s).or_else(|| entry(&bare(&s)))).unwrap_or_else(|| {
            words.iter().map(|w| bare(w)).find(|w| !w.is_empty()).unwrap_or_default()
        })
    }

    fn travel(&mut self, backwards: bool) -> Outcome {
        let from = if backwards { &mut self.back } else { &mut self.forward };
        let Some(visit) = from.pop() else { return Nothing };
        let here = self.here();
        if backwards { &mut self.forward } else { &mut self.back }.extend(here);
        self.go(&visit.word);
        self.scroll_to(visit.scroll);
        Redraw
    }

    fn scroll_to(&mut self, y: f64) -> Outcome {
        let view = self.areas().body();
        let Some(entry) = &mut self.entry else { return Nothing };
        let y = y.clamp(0.0, entry.scroll_limit(&self.ui, y.max(0.0), view));
        if y == self.scroll {
            return Nothing;
        }
        self.scroll = y;
        self.note = None;
        Redraw
    }

    pub fn scroll_by(&mut self, dy: f64) -> Outcome {
        self.scroll_to(self.scroll + dy)
    }

    fn jump(&mut self, section: Section) -> Outcome {
        let Some(top) = self.entry.as_mut().and_then(|e| e.section_top(&self.ui, section)) else { return Nothing };
        self.scroll_to(top)
    }

    /// Moves to the next link, starting from the top of what is on screen.
    fn step_link(&mut self, backwards: bool) -> Outcome {
        let view = self.areas().body();
        let Some(entry) = &mut self.entry else { return Nothing };
        entry.scroll_limit(&self.ui, self.scroll + view, view);
        let links: Vec<(usize, usize)> =
            entry.blocks.iter().enumerate().flat_map(|(b, block)| (0..block.links.len()).map(move |l| (b, l))).collect();
        let on_screen = |&(b, _): &(usize, usize)| entry.span(b).0 >= self.scroll;
        let next = match self.active {
            Some(at) if backwards => links.iter().rev().find(|&&l| l < at),
            Some(at) => links.iter().find(|&&l| l > at),
            None => links.iter().find(|l| on_screen(l)),
        };
        let Some(&next) = next else { return Nothing };
        let (top, bottom) = entry.span(next.0);
        self.point_at(Some(next));
        if top < self.scroll {
            self.scroll_to(top - 10.0);
        } else if bottom > self.scroll + view - 30.0 {
            self.scroll_to(bottom - view + 40.0);
        }
        Redraw
    }

    /// Edits the query and searches again.
    fn edit(&mut self, change: impl FnOnce(&mut Field)) -> Outcome {
        // Typing over a finished look-up starts a new one; keep the old.
        if self.field.selected {
            self.back.extend(self.here());
            self.forward.clear();
        }
        let before = std::mem::take(&mut self.field.text);
        self.field.text.clone_from(&before);
        change(&mut self.field);
        if self.field.text != before {
            self.search();
        }
        Redraw
    }

    pub fn key(&mut self, key: Key, ctrl: bool, alt: bool) -> Outcome {
        let page = self.areas().body() - 60.0;
        match key {
            Key::Escape => return Quit,
            Key::Tab => return self.step_link(false),
            Key::BackTab => return self.step_link(true),
            Key::Left if alt => return self.travel(true),
            Key::Right if alt => return self.travel(false),
            Key::Up => self.choose(self.chosen.saturating_sub(1)),
            Key::Down => self.choose(self.chosen + 1),
            Key::PageUp => return self.scroll_by(-page),
            Key::PageDown => return self.scroll_by(page),
            Key::Home if ctrl => return self.scroll_to(0.0),
            Key::End if ctrl => return self.scroll_to(f64::MAX),
            Key::Home => self.field.home(),
            Key::End => self.field.end(),
            Key::Left => self.field.left(ctrl),
            Key::Right => self.field.right(),
            Key::Backspace => return self.edit(|f| f.backspace(ctrl)),
            Key::Delete => return self.edit(Field::delete),
            Key::Enter => match self.active_link() {
                Some(word) => self.visit(&word),
                None => return self.accept(),
            },
            Key::Text(t) if ctrl => match t {
                "d" => return self.jump(Section::Definitions),
                "s" => return self.jump(Section::Synonyms),
                "o" => return self.jump(Section::Origin),
                "r" => return self.jump(Section::Related),
                "a" => self.field.selected = !self.field.text.is_empty(),
                "u" => return self.edit(|f| f.set("", false)),
                "w" => return self.edit(|f| f.backspace(true)),
                _ => return Nothing,
            },
            Key::Text(_) if alt => return Nothing,
            Key::Text(t) => return self.edit(|f| f.insert(t)),
        }
        Redraw
    }

    /// Takes the word on show as the query.
    fn accept(&mut self) -> Outcome {
        let Some(word) = self.word() else { return Nothing };
        self.field.set(word, true);
        Redraw
    }

    fn active_link(&self) -> Option<String> {
        let (b, l) = self.active?;
        Some(self.entry.as_ref()?.blocks[b].links[l].target.clone())
    }

    /// The entry text at a window position.
    fn hit(&self, x: f64, y: f64) -> Option<(usize, usize)> {
        let top = self.areas().top;
        self.entry.as_ref().filter(|_| y >= top)?.hit(x - PAD, y - top + self.scroll)
    }

    /// Makes `link` the active one, and says whether that is news.
    fn point_at(&mut self, link: Option<(usize, usize)>) -> bool {
        let changed = link != self.active;
        self.hovered = false;
        if changed {
            self.active = link;
            self.note = None;
        }
        changed
    }

    /// The link under the pointer.
    pub fn hovered(&self) -> Option<(usize, usize)> {
        self.active.filter(|_| self.hovered)
    }

    /// Shows what the active link means.
    pub fn explain(&mut self) -> Outcome {
        self.note = self.active_link().zip(self.dict).and_then(|(word, d)| {
            let entry = d.entry(d.find(&word)?);
            // For "plural of cat", what a cat is says more.
            let main = entry.lines().find_map(|l| l.strip_prefix(MAIN as char)).and_then(|w| d.find(w));
            gist(main.map_or(entry, |i| d.entry(i)))
        });
        if self.note.is_some() { Redraw } else { Nothing }
    }

    /// Pointer moved. Also says whether it is over something clickable.
    pub fn hover(&mut self, x: f64, y: f64) -> (Outcome, bool) {
        let hit = self.hit(x, y);
        let link = self.entry.as_ref().zip(hit).and_then(|(e, h)| e.link_at(h));
        let changed = self.point_at(link);
        self.hovered = true;
        // The arrow comes and goes with the pointer, if there is a word to go
        // back to.
        let before = self.arrow();
        self.inside = x >= 0.0;
        self.on_arrow = (0.0..ARROW).contains(&x) && (0.0..HEADER).contains(&y);
        let changed = changed || self.arrow() != before;
        let clickable = link.is_some() || self.arrow() == Some(true) || self.ui.choice_at(self.areas(), &self.choices(), x, y).is_some();
        (if changed { Redraw } else { Nothing }, clickable)
    }

    /// The arrow back, if it shows, and whether the pointer is on it.
    fn arrow(&self) -> Option<bool> {
        (self.inside && !self.back.is_empty()).then_some(self.on_arrow)
    }

    pub fn click(&mut self, x: f64, y: f64) -> Outcome {
        if self.arrow() == Some(true) {
            return self.back();
        }
        if let Some(i) = self.ui.choice_at(self.areas(), &self.choices(), x, y) {
            self.choose(self.chosen + 1 + i);
            return self.accept();
        }
        let Some((entry, hit)) = self.entry.as_ref().zip(self.hit(x, y)) else {
            return if y < HEADER { Drag } else { Nothing };
        };
        let target = match entry.link_at(hit) {
            Some((b, l)) => Some(entry.blocks[b].links[l].target.clone()),
            // Every word is a link if the dictionary has it.
            None => entry.word_at(hit).filter(|w| self.dict.is_some_and(|d| d.find(w).is_some())),
        };
        match target {
            Some(word) => {
                self.visit(&word);
                Redraw
            }
            None => Nothing,
        }
    }

    /// See [`Ui::warm`].
    pub fn warm(&self, step: usize) -> bool {
        self.ui.warm(step)
    }

    pub fn back(&mut self) -> Outcome {
        self.travel(true)
    }

    pub fn forward(&mut self) -> Outcome {
        self.travel(false)
    }

    pub fn draw(&mut self, cr: &cairo::Context) -> Result<(), cairo::Error> {
        let (word, areas) = (self.word(), self.areas());
        let query = self.field.text.as_str();
        let ghost = match word {
            None if query.is_empty() => "Look up a word".to_owned(),
            None => String::new(),
            // Finish the word being typed, or show what was found instead.
            Some(w) => match w.get(..query.len()) {
                Some(start) if start.eq_ignore_ascii_case(query) => w[query.len()..].to_owned(),
                _ => format!("\u{2002}{w}"),
            },
        };
        let nothing = format!("No entry for “{}”, or anything spelled like it.", query.trim());
        let message = match (self.dict, word) {
            (None, _) => Some(NO_DICTIONARY),
            (_, Some(_)) => None,
            _ if query.trim().is_empty() => None,
            _ => Some(nothing.as_str()),
        };
        let frame = Frame {
            query,
            caret: self.field.caret,
            selected: self.field.selected,
            ghost: &ghost,
            choices: &self.choices(),
            scroll: self.scroll,
            active: self.active,
            note: self.note.as_deref(),
            message,
            arrow: self.arrow(),
            edge: self.edge,
        };
        self.ui.draw(cr, areas, &frame, self.entry.as_mut())
    }
}

/// The first sense of an entry in one line, after its part of speech. Passes
/// over headings such as "Terms relating to animals", which explain nothing.
fn gist(entry: &str) -> Option<String> {
    let mut speech = "";
    let mut heading = None;
    for line in entry.lines().filter(|l| !l.is_empty()) {
        let mut fields = line[1..].split('\t');
        match line.as_bytes()[0] {
            POS if speech.is_empty() => speech = fields.next()?,
            b'1'..=b'3' => {
                let gist = format!("{LABEL}{speech}{UNLABEL}\u{2002}{}", fields.nth(1)?);
                if !line.contains("\tTerms ") && !line.contains("\tSenses ") {
                    return Some(gist);
                }
                heading.get_or_insert(gist);
            }
            _ => {}
        }
    }
    heading
}

#[cfg(test)]
mod tests {
    use super::*;
    use fdict_core::{dict, dict::Record, fold};

    /// `cat` links to `mammal`; `mammal` is long enough to scroll.
    fn app() -> App {
        let long = (1..90).map(|n| format!("1{n}\tan \x01animal\x02 of kind {n}\n")).collect::<String>();
        let entry = |w: &str| match w {
            "cat" => "Hnoun\t\tcats\n11\tA small \x01mammal\x02 with fur.\nTpet\t\x01kitty\x02\nE\tFrom Latin.\n".to_owned(),
            "felines" => "Hnoun\t\t\n11\tplural of \x01cat\x02\nMcat\n".to_owned(),
            "mammal" => format!("Hnoun\t\t\n{long}E\tFrom Latin.\n"),
            _ => format!("Hnoun\t\t\n11\t{w}\n"),
        };
        let mut records: Vec<Record> = ["cat", "catalogue", "felines", "fur", "mammal", "animal", "kitty"]
            .iter()
            .map(|w| Record { key: fold(w), head: w.to_string(), rank: 1, entry: entry(w) })
            .collect();
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("fdict-app-{}-{n}", std::process::id()));
        dict::write(&mut std::fs::File::create(&path).unwrap(), &mut records).unwrap();
        let d = Dict::open(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        App::new(Some(Box::leak(Box::new(d))), Config::default())
    }

    fn press(a: &mut App, key: Key) -> Outcome {
        a.key(key, false, false)
    }

    fn type_in(a: &mut App, text: &str) {
        for c in text.chars() {
            press(a, Key::Text(&c.to_string()));
        }
    }

    fn draw(a: &mut App) {
        let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 460, 690).unwrap();
        a.draw(&cairo::Context::new(&surface).unwrap()).unwrap();
    }

    #[test]
    fn typing_shows_the_best_match_at_once() {
        let mut a = app();
        assert_eq!(a.word(), None);
        type_in(&mut a, "ca");
        assert_eq!(a.word(), Some("cat"));
        press(&mut a, Key::Down);
        assert_eq!(a.word(), Some("catalogue"));
        press(&mut a, Key::Down);
        assert_eq!(a.word(), Some("catalogue"));
    }

    #[test]
    fn links_can_be_followed_and_undone_from_the_keyboard() {
        let mut a = app();
        type_in(&mut a, "cat");
        press(&mut a, Key::Tab);
        press(&mut a, Key::Enter);
        assert_eq!(a.word(), Some("mammal"));
        a.scroll_by(200.0);
        let scrolled = a.scroll;
        assert!(scrolled > 0.0);
        a.key(Key::Left, false, true);
        assert_eq!(a.word(), Some("cat"));
        a.key(Key::Right, false, true);
        assert_eq!((a.word(), a.scroll), (Some("mammal"), scrolled));
    }

    #[test]
    fn typing_after_a_link_starts_a_new_word_and_keeps_history() {
        let mut a = app();
        a.visit("cat");
        type_in(&mut a, "fur");
        assert_eq!((a.word(), a.field.text.as_str()), (Some("fur"), "fur"));
        a.back();
        assert_eq!(a.word(), Some("cat"));
    }

    #[test]
    fn sections_jump_and_scrolling_stops_at_the_ends() {
        let mut a = app();
        a.visit("mammal");
        assert_eq!(a.scroll_by(-50.0), Nothing);
        assert_eq!(a.key(Key::Text("o"), true, false), Redraw);
        let origin = a.scroll;
        assert_eq!(a.key(Key::End, true, false), Nothing);
        assert!(origin > 1000.0);
        assert_eq!(a.key(Key::Text("s"), true, false), Nothing);
        a.key(Key::Text("d"), true, false);
        assert_eq!(a.scroll, 0.0);
    }

    #[test]
    fn plain_words_and_other_matches_are_clickable() {
        let mut a = app();
        a.visit("cat");
        draw(&mut a);
        // Find "fur", which is not marked up as a link, by sweeping the page.
        let at = (0..400).map(|x| (x as f64, HEADER + 34.0)).find(|&(x, y)| {
            a.hit(x, y).and_then(|h| a.entry.as_ref().unwrap().word_at(h)).as_deref() == Some("fur")
        });
        let (x, y) = at.expect("the word is on screen");
        assert_eq!(a.click(x, y), Redraw);
        assert_eq!(a.word(), Some("fur"));
        type_in(&mut a, "cat");
        assert_eq!(a.choices(), ["catalogue"]);
        assert_eq!(a.click(PAD + 5.0, HEADER + 2.0), Redraw);
        assert_eq!(a.word(), Some("catalogue"));
    }

    #[test]
    fn picks_a_word_out_of_highlighted_text() {
        let a = app();
        for (text, word) in [
            ("mammal", "mammal"),
            (" \u{201c}Mammal,\u{201d}\n", "mammal"),
            ("cat, fur and all that", "cat"),
            ("cata\u{ad}logue", "catalogue"),
            ("(zyx) cat", "zyx"),
            ("\u{2014} fur", "fur"),
            ("  \n", ""),
            ("...", ""),
            ("cat fur cat fur cat fur", "cat"),
            ("cat fur cat fur cat fur cat", ""),
        ] {
            assert_eq!(a.pick(text), word, "from {text:?}");
        }
    }

    #[test]
    fn other_matches_show_only_while_choosing() {
        let mut a = app();
        type_in(&mut a, "cat");
        let typing = a.areas().top;
        press(&mut a, Key::Enter);
        assert!(a.choices().is_empty() && a.areas().top < typing);
        a.visit("cat");
        assert!(a.choices().is_empty());
    }

    #[test]
    fn an_arrow_leads_back_while_the_pointer_is_over_the_window() {
        let mut a = app();
        type_in(&mut a, "cat");
        a.hover(10.0, 40.0);
        assert_eq!(a.arrow(), None);
        assert_eq!(a.click(10.0, 40.0), Drag);
        a.visit("mammal");
        a.visit("fur");
        // It shows at once, for the pointer has just clicked a link.
        a.hover(200.0, 300.0);
        assert_eq!(a.arrow(), Some(false));
        assert_eq!(a.hover(10.0, 40.0), (Redraw, true));
        draw(&mut a);
        a.click(10.0, 40.0);
        assert_eq!(a.word(), Some("mammal"));
        a.click(10.0, 40.0);
        assert_eq!((a.word(), a.arrow()), (Some("cat"), None));
        a.forward();
        assert_eq!(a.hover(-1.0, -1.0).0, Redraw);
        assert_eq!(a.arrow(), None);
    }

    #[test]
    fn a_word_form_brings_its_main_word_with_it() {
        let mut a = app();
        a.visit("felines");
        assert_eq!(a.word(), Some("felines"));
        // Down to the main word's origin, which only a full layout reaches.
        a.key(Key::Text("o"), true, false);
        draw(&mut a);
        let entry = a.entry.as_ref().unwrap();
        let links: Vec<&str> = entry.blocks.iter().flat_map(|b| &b.links).map(|l| l.target.as_str()).collect();
        assert_eq!(links, ["cat", "mammal", "kitty"]);
        assert!(entry.sections.iter().all(|s| s.1.is_some()));
        let d = a.dict.unwrap();
        assert_eq!(d.lines(d.find("felines").unwrap()).len(), 2 + 1 + 4);
    }

    #[test]
    fn a_link_can_be_explained_until_something_moves() {
        let mut a = app();
        a.visit("cat");
        assert_eq!(a.explain(), Nothing);
        draw(&mut a);
        let over_a_link = |a: &mut App| {
            let (w, h) = (a.size.0 as usize, a.size.1 as usize);
            let mut spots = (0..h).step_by(4).flat_map(|y| (0..w).step_by(4).map(move |x| (x as f64, y as f64)));
            spots.any(|(x, y)| {
                a.hover(x, y);
                a.hovered().is_some()
            })
        };
        assert!(over_a_link(&mut a));
        assert_eq!(a.explain(), Redraw);
        assert!(a.note.as_ref().unwrap().contains("of kind 1"));
        draw(&mut a);
        a.hover(-1.0, -1.0);
        assert_eq!((&a.note, a.active), (&None, None));
        // Tab picks a link but does not count as resting on it.
        press(&mut a, Key::Tab);
        assert!(a.active.is_some() && a.hovered().is_none());
        // The pointer moving onto that same link does.
        assert!(over_a_link(&mut a));
    }

    #[test]
    fn the_gist_skips_headings_but_not_everything() {
        let speech = format!("{LABEL}noun{UNLABEL}\u{2002}");
        let gist = |e: &str| gist(e).map(|g| g.strip_prefix(&speech).unwrap().to_owned());
        assert_eq!(gist("P/kat/\nHnoun\t1\tcats\n11\tTerms relating to animals.\n2a\tA small beast.\n").as_deref(), Some("A small beast."));
        assert_eq!(gist("Hnoun\t\t\n11\tTerms of address.\n").as_deref(), Some("Terms of address."));
        assert_eq!(gist("Hnoun\t\t\n"), None);
    }

    #[test]
    fn draws_every_state_without_error() {
        let mut a = app();
        draw(&mut a);
        for text in ["cat", "zzzzzz", "é"] {
            a.key(Key::Text("u"), true, false);
            type_in(&mut a, text);
            draw(&mut a);
        }
        a.visit("cat");
        press(&mut a, Key::Tab);
        draw(&mut a);
        draw(&mut App::new(None, Config::default()));
    }
}
