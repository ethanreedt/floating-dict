//! Text layout and drawing. Knows nothing about Wayland: it draws to any Cairo
//! context, in logical pixels.

use crate::config::{Color, Config};
use cairo::Context as Cairo;
use fdict_core::markup::*;
use pango::{AttrColor, AttrFontDesc, AttrInt, AttrList, FontDescription, Layout, SCALE, Style, Weight, prelude::FontMapExt};
use rustix::fs::{MemfdFlags, memfd_create};
use std::{f64::consts::PI, fs::File, io::Write, os::fd::IntoRawFd, str::Lines};

pub const PAD: f64 = 26.0;
pub const HEADER: f64 = 72.0;
pub const FOOTER: f64 = 34.0;
pub const ROW: f64 = 25.0;
const INDEX_WIDTH: f64 = 158.0;
const INDENT: f64 = 22.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Section {
    Definitions,
    Synonyms,
    Origin,
    Related,
}

impl Section {
    fn of(kind: u8) -> Section {
        match kind {
            THESAURUS => Section::Synonyms,
            ORIGIN => Section::Origin,
            RELATED => Section::Related,
            _ => Section::Definitions,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Section::Definitions => "Definitions",
            Section::Synonyms => "Synonyms",
            Section::Origin => "Origin",
            Section::Related => "Related",
        }
    }
}

/// Every text style there is. Fontconfig takes about 3 ms to resolve each new
/// combination of font and size, so the list is short and [`Ui::warm`] visits
/// it before the user does.
#[derive(Clone, Copy, PartialEq)]
enum Face {
    Head,
    Body,
    BodySemibold,
    Italic,
    PartOfSpeech,
    Small,
}
use Face::*;

impl Face {
    const ALL: [Face; 6] = [Head, Body, Small, Italic, PartOfSpeech, BodySemibold];

    fn font(self, c: &Config) -> FontDescription {
        let (scale, weight) = match self {
            Head => (2.4, Weight::Medium),
            Body | Italic => (1.0, Weight::Normal),
            BodySemibold => (1.0, Weight::Semibold),
            PartOfSpeech => (1.1, Weight::Semibold),
            Small => (0.93, Weight::Normal),
        };
        let mut font = FontDescription::new();
        font.set_family(&c.font);
        font.set_size((c.size * scale * SCALE as f64) as i32);
        font.set_weight(weight);
        font.set_style(if matches!(self, Head | Italic | PartOfSpeech) { Style::Italic } else { Style::Normal });
        font
    }
}

/// Scripts that turn up in origins, plus the signs we draw ourselves.
const SCRIPTS: [(Face, &str); 9] = [
    (Small, "≈≠"),
    (Body, "ˈʃəɹ"),
    (Body, "Ωἀ"),
    (Body, "Ж"),
    (Body, "ש"),
    (Body, "س"),
    (Body, "स"),
    (Body, "漢"),
    (Body, "𐍆"),
];

/// The program carries its typeface, so it looks the same everywhere and has
/// the phonetic letters. Licence: `fonts/OFL.txt`.
const FONTS: [&[u8]; 2] = [include_bytes!("../fonts/EBGaramond.ttf"), include_bytes!("../fonts/EBGaramond-Italic.ttf")];

/// Makes [`FONTS`] known to this process alone. Pango only takes paths, hence
/// the files in memory. They stay open because Pango reads them when it needs to.
fn load_fonts(map: &pango::FontMap) -> Result<(), Box<dyn std::error::Error>> {
    for font in FONTS {
        let mut file = File::from(memfd_create("fdict-font", MemfdFlags::CLOEXEC)?);
        file.write_all(font)?;
        map.add_font_file(format!("/proc/self/fd/{}", file.into_raw_fd()))?;
    }
    Ok(())
}

/// Fonts, colours and sizes.
pub struct Ui {
    pub config: Config,
    context: pango::Context,
    fonts: [FontDescription; Face::ALL.len()],
}

/// Where things are, for a window of a given size.
#[derive(Clone, Copy)]
pub struct Areas {
    pub width: f64,
    pub height: f64,
}

impl Areas {
    /// Left edge of the index of matches, down the right side.
    pub fn index(self) -> f64 {
        self.width - INDEX_WIDTH
    }
    pub fn body(self) -> f64 {
        self.height - HEADER - FOOTER
    }
    pub fn rows(self) -> usize {
        ((self.height - 28.0) / ROW) as usize
    }
    pub fn row_at(self, x: f64, y: f64) -> Option<usize> {
        (x >= self.index() && y >= 14.0).then_some(((y - 14.0) / ROW) as usize)
    }
}

struct Paragraph<'a> {
    ui: &'a Ui,
    face: Face,
    text: String,
    attrs: AttrList,
    links: Vec<Link>,
}

pub struct Link {
    pub start: usize,
    pub end: usize,
    pub target: String,
}

impl Ui {
    pub fn new(config: Config) -> Ui {
        let map = pangocairo::FontMap::default();
        if let Err(e) = load_fonts(&map) {
            eprintln!("fdict: cannot load its own typeface: {e}");
        }
        let context = map.create_context();
        context.set_language(Some(&pango::Language::from_string("en")));
        let mut fonts = Face::ALL;
        fonts.sort_unstable_by_key(|f| *f as usize);
        Ui { fonts: fonts.map(|f| f.font(&config)), config, context }
    }

    /// Loads the `step`th font or script, or returns `false` when all are in.
    /// Run between events, so that no keystroke has to wait for a font.
    pub fn warm(&self, step: usize) -> bool {
        let fonts = Face::ALL.iter().map(|&f| (f, "a"));
        let Some((face, sample)) = fonts.chain(SCRIPTS).nth(step) else { return false };
        let mut p = self.paragraph(face);
        p.span(sample, face, self.config.text);
        p.layout(None).size();
        true
    }

    fn paragraph(&self, face: Face) -> Paragraph<'_> {
        Paragraph { ui: self, face, text: String::new(), attrs: AttrList::new(), links: Vec::new() }
    }
}

impl Paragraph<'_> {
    fn span(&mut self, text: &str, face: Face, color: Color) -> &mut Self {
        let start = self.text.len();
        self.text.push_str(text);
        self.style(start, self.text.len(), face, color);
        self
    }

    fn style(&self, start: usize, end: usize, face: Face, color: Color) {
        let c = |v: f64| (v * 65535.0) as u16;
        self.attribute(start, end, AttrColor::new_foreground(c(color.0), c(color.1), c(color.2)));
        if face != self.face {
            self.attribute(start, end, AttrFontDesc::new(&self.ui.fonts[face as usize]));
        }
    }

    fn attribute(&self, start: usize, end: usize, a: impl Into<pango::Attribute>) {
        let mut a = a.into();
        a.set_start_index(start as u32);
        a.set_end_index(end as u32);
        self.attrs.insert(a);
    }

    /// Adds marked-up text, colouring links and usage labels.
    fn rich(&mut self, src: &str, face: Face, color: Color) -> &mut Self {
        let r = Rich::parse(src);
        let at = self.text.len();
        self.span(&r.text, face, color);
        for (start, end) in r.labels {
            self.style(at + start, at + end, Italic, self.ui.config.muted);
        }
        for (start, end, target) in r.links {
            self.style(at + start, at + end, face, self.ui.config.link);
            self.links.push(Link { start: at + start, end: at + end, target });
        }
        self
    }

    fn layout(&self, width: Option<f64>) -> Layout {
        let layout = Layout::new(&self.ui.context);
        layout.set_font_description(Some(&self.ui.fonts[self.face as usize]));
        layout.set_text(&self.text);
        layout.set_attributes(Some(&self.attrs));
        if let Some(width) = width {
            layout.set_width((width * SCALE as f64) as i32);
            layout.set_wrap(pango::WrapMode::WordChar);
            layout.set_line_spacing(1.12);
        }
        layout
    }
}

fn size(layout: &Layout) -> (f64, f64) {
    let (w, h) = layout.size();
    (w as f64 / SCALE as f64, h as f64 / SCALE as f64)
}

pub struct Block {
    layout: Layout,
    /// Sense number, drawn in the margin.
    number: Option<Layout>,
    x: f64,
    y: f64,
    height: f64,
    pub links: Vec<Link>,
}

/// One entry, laid out only as far down as anyone has looked: the longest
/// entries have hundreds of paragraphs, and a keystroke pays for one screen.
pub struct Entry {
    lines: Lines<'static>,
    width: f64,
    pub blocks: Vec<Block>,
    /// Height laid out so far.
    height: f64,
    section: Section,
    /// Sections this entry has, and the top of each once it is laid out.
    pub sections: Vec<(Section, Option<f64>)>,
}

impl Entry {
    pub fn new(source: &'static str, width: f64) -> Entry {
        let mut sections: Vec<(Section, Option<f64>)> = Vec::new();
        for line in source.lines().filter(|l| !l.is_empty()) {
            let s = Section::of(line.as_bytes()[0]);
            if sections.last().is_none_or(|l| l.0 != s) {
                sections.push((s, None));
            }
        }
        if let Some(first) = sections.first_mut() {
            first.1 = Some(0.0);
        }
        Entry { lines: source.lines(), width, blocks: Vec::new(), height: 0.0, section: Section::Definitions, sections }
    }

    /// Lays out until `done` or the end of the entry.
    fn extend(&mut self, ui: &Ui, done: impl Fn(&Entry) -> bool) {
        while !done(self) {
            let Some(line) = self.lines.next() else { return };
            if !line.is_empty() {
                self.push(ui, line);
            }
        }
    }

    /// The furthest this entry can scroll, given that it wants to reach `y`.
    pub fn scroll_limit(&mut self, ui: &Ui, y: f64, view: f64) -> f64 {
        self.extend(ui, |e| e.height > y + view + 40.0);
        (self.height + 12.0 - view).max(0.0)
    }

    pub fn section_top(&mut self, ui: &Ui, section: Section) -> Option<f64> {
        let top = |e: &Entry| e.sections.iter().find(|s| s.0 == section)?.1;
        self.sections.iter().find(|s| s.0 == section)?;
        self.extend(ui, |e| top(e).is_some());
        top(self)
    }

    /// The section being read. At the very end that is the last one, even if
    /// it is too short to reach the top of the window.
    fn section_at(&self, y: f64, view: f64) -> Option<Section> {
        if y > 0.0 && y + view >= self.height {
            return self.sections.last().map(|s| s.0);
        }
        self.sections.iter().rfind(|s| s.1.is_some_and(|top| top <= y + 8.0)).map(|s| s.0)
    }

    fn push(&mut self, ui: &Ui, line: &'static str) {
        let (kind, rest) = (line.as_bytes()[0], line.get(1..).unwrap_or(""));
        let c = &ui.config;

        let section = Section::of(kind);
        if section != self.section {
            self.section = section;
            self.height += 20.0;
            let top = self.height;
            if let Some(s) = self.sections.iter_mut().find(|s| s.0 == section) {
                s.1 = Some(top);
            }
            let mut p = ui.paragraph(BodySemibold);
            p.span(section.name(), BodySemibold, c.text);
            self.add(p, 0.0, 0.0, None);
        }

        let mut f = rest.split('\t');
        let mut field = || f.next().unwrap_or("");
        match kind {
            PRON => {
                let (ipa, accent, respelling) = (field(), field(), field());
                let mut p = ui.paragraph(Body);
                respell(&mut p, respelling, c);
                p.span(ipa, Body, c.muted);
                if !accent.is_empty() {
                    p.span(&format!("\u{2002}{accent}"), Small, c.muted);
                }
                self.add(p, 0.0, 0.0, None);
            }
            POS => {
                let (name, etymology, forms) = (field(), field(), field());
                let mut p = ui.paragraph(PartOfSpeech);
                p.span(name, PartOfSpeech, c.text);
                p.span(&superscript(etymology), Body, c.muted);
                if !forms.is_empty() {
                    p.span(&format!("\u{2003}{forms}"), Body, c.muted);
                }
                self.add(p, 0.0, 14.0, None);
            }
            b'1'..=b'3' => {
                let depth = (kind - b'1') as f64;
                let number = field();
                let mut p = ui.paragraph(Body);
                p.rich(field(), Body, c.text);
                self.add(p, (depth + 1.0) * INDENT, 6.0, Some((number, ui)));
            }
            EXAMPLE => {
                let mut p = ui.paragraph(Italic);
                p.rich(rest, Italic, c.muted);
                self.add_below(p, 2.0);
            }
            SYN | ANT => {
                let mut p = ui.paragraph(Small);
                p.span(if kind == SYN { "≈\u{2002}" } else { "≠\u{2002}" }, Small, c.muted);
                p.rich(rest, Small, c.muted);
                self.add_below(p, 3.0);
            }
            THESAURUS => {
                let (meaning, words) = (field(), field());
                let mut p = ui.paragraph(Body);
                p.rich(words, Body, c.text);
                if !meaning.is_empty() {
                    p.span(&format!("\u{2003}{meaning}"), Italic, c.muted);
                }
                self.add(p, 0.0, 7.0, None);
            }
            ORIGIN => {
                let number = field();
                let mut p = ui.paragraph(Body);
                p.rich(field(), Body, c.text);
                let numbered = !number.is_empty();
                self.add(p, if numbered { INDENT } else { 0.0 }, 7.0, numbered.then_some((number, ui)));
            }
            RELATED => {
                let mut p = ui.paragraph(Body);
                p.rich(rest, Body, c.muted);
                self.add(p, 0.0, 7.0, None);
            }
            _ => {}
        }
    }

    /// Adds a paragraph in line with the text of the one above.
    fn add_below(&mut self, p: Paragraph, gap: f64) {
        let x = self.blocks.last().map_or(0.0, |b| b.x);
        self.add(p, x, gap, None);
    }

    fn add(&mut self, mut p: Paragraph, x: f64, gap: f64, number: Option<(&str, &Ui)>) {
        let layout = p.layout(Some(self.width - x));
        let height = size(&layout).1;
        let number = number.map(|(n, ui)| {
            let mut p = ui.paragraph(Body);
            p.span(n, Body, ui.config.muted);
            p.layout(None)
        });
        let y = self.height + if self.blocks.is_empty() { 0.0 } else { gap };
        self.height = y + height;
        self.blocks.push(Block { layout, number, x, y, height, links: std::mem::take(&mut p.links) });
    }

    /// Text at a point in entry coordinates: `(block, byte offset)`.
    pub fn hit(&self, x: f64, y: f64) -> Option<(usize, usize)> {
        let i = self.blocks.partition_point(|b| b.y + b.height <= y);
        let b = self.blocks.get(i).filter(|b| y >= b.y)?;
        let (inside, at, _) = b.layout.xy_to_index(((x - b.x) * SCALE as f64) as i32, ((y - b.y) * SCALE as f64) as i32);
        inside.then_some((i, at as usize))
    }

    /// The link at a hit, as `(block, link)`.
    pub fn link_at(&self, (block, at): (usize, usize)) -> Option<(usize, usize)> {
        let i = self.blocks[block].links.iter().position(|l| (l.start..l.end).contains(&at))?;
        Some((block, i))
    }

    pub fn word_at(&self, (block, at): (usize, usize)) -> Option<String> {
        let text = self.blocks[block].layout.text();
        let part = |c: char| c.is_alphabetic() || matches!(c, '\'' | '’' | '-');
        text.get(at..)?.chars().next().filter(|&c| part(c))?;
        let start = text[..at].rfind(|c| !part(c)).map_or(0, |i| i + text[i..].chars().next().unwrap().len_utf8());
        let end = text[at..].find(|c| !part(c)).map_or(text.len(), |i| at + i);
        Some(text[start..end].trim_matches(['\'', '’', '-']).to_owned()).filter(|w| !w.is_empty())
    }

    pub fn span(&self, block: usize) -> (f64, f64) {
        let b = &self.blocks[block];
        (b.y, b.y + b.height)
    }
}

/// Draws the respelling so stress can be seen, by weight and shade alone: it
/// is there to be glanced at, not to compete with the definitions.
fn respell(p: &mut Paragraph, respelling: &str, c: &Config) {
    if respelling.is_empty() {
        return;
    }
    for word in respelling.split(' ') {
        for (i, syllable) in word.split('|').enumerate() {
            if i > 0 {
                p.span("·", Body, c.muted);
            }
            match syllable.as_bytes().first() {
                Some(b'\'') => p.span(&syllable[1..], BodySemibold, c.text),
                Some(b',') => p.span(&syllable[1..], Body, c.text),
                _ => p.span(syllable, Body, c.muted),
            };
        }
        p.span("\u{2003}", Body, c.muted);
    }
}

fn superscript(number: &str) -> String {
    const DIGITS: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];
    number.chars().filter_map(|c| DIGITS.get(c.to_digit(10)? as usize)).collect()
}

/// Everything on screen that is not the entry itself.
pub struct Frame<'a> {
    pub query: &'a str,
    pub caret: usize,
    pub selected: bool,
    pub ghost: &'a str,
    pub matches: Vec<&'a str>,
    pub chosen: usize,
    pub scroll: f64,
    /// Link under the pointer or picked with Tab.
    pub active: Option<(usize, usize)>,
    /// Section just jumped to.
    pub section: Option<Section>,
    pub message: Option<&'a str>,
    /// Whether the window has to draw its own edge.
    pub edge: bool,
}

impl Ui {
    pub fn draw(&self, cr: &Cairo, a: Areas, f: &Frame, entry: Option<&mut Entry>) -> Result<(), cairo::Error> {
        let c = &self.config;
        cr.set_operator(cairo::Operator::Source);
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.0);
        cr.paint()?;
        cr.set_operator(cairo::Operator::Over);
        cr.save()?;
        if f.edge {
            rounded(cr, 0.0, 0.0, a.width, a.height, c.radius);
            cr.clip();
        }
        source(cr, c.bg);
        cr.paint()?;
        source(cr, c.index);
        cr.rectangle(a.index(), 0.0, INDEX_WIDTH, a.height);
        cr.fill()?;

        self.draw_header(cr, a, f)?;
        self.draw_index(cr, a, f)?;
        if let Some(message) = f.message {
            let mut p = self.paragraph(Body);
            p.span(message, Body, c.muted);
            let layout = p.layout(Some(a.index() - 2.0 * PAD));
            let mut tabs = pango::TabArray::new(1, false);
            tabs.set_tab(0, pango::TabAlign::Left, (c.size * 13.0 * SCALE as f64) as i32);
            layout.set_tabs(Some(&tabs));
            cr.move_to(PAD, HEADER);
            pangocairo::functions::show_layout(cr, &layout);
        }
        if let Some(entry) = entry {
            self.draw_entry(cr, a, f, entry)?;
            self.draw_footer(cr, a, f, entry)?;
        }
        cr.restore()?;
        if f.edge {
            rounded(cr, 0.5, 0.5, a.width - 1.0, a.height - 1.0, c.radius - 0.5);
            source(cr, c.line);
            cr.set_line_width(1.0);
            cr.stroke()?;
        }
        Ok(())
    }

    /// The query field, set as the headword of the entry below it.
    fn draw_header(&self, cr: &Cairo, a: Areas, f: &Frame) -> Result<(), cairo::Error> {
        let c = &self.config;
        let mut p = self.paragraph(Head);
        p.span(f.query, Head, c.text);
        p.span(f.ghost, Head, blend(c.muted, c.bg, 0.45));
        let layout = p.layout(None);
        let caret = layout.index_to_pos(f.caret as i32);
        let unit = SCALE as f64;
        let (caret_x, line) = (caret.x() as f64 / unit, caret.height() as f64 / unit);
        let y = HEADER - 12.0 - line;
        let room = a.index() - 2.0 * PAD;
        // Long queries slide left so the caret stays in view.
        let x = PAD - (caret_x - room).max(0.0);
        cr.save()?;
        cr.rectangle(PAD - 4.0, 0.0, room + 8.0, HEADER);
        cr.clip();
        if f.selected {
            let width = layout.index_to_pos(f.query.len() as i32).x() as f64 / unit;
            source(cr, c.raised);
            rounded(cr, x - 4.0, y + 3.0, width + 8.0, line - 1.0, 4.0);
            cr.fill()?;
        }
        cr.move_to(x, y);
        pangocairo::functions::show_layout(cr, &layout);
        source(cr, c.caret);
        cr.rectangle((x + caret_x).round(), y + 6.0, 2.0, line - 10.0);
        cr.fill()?;
        cr.restore()
    }

    fn draw_index(&self, cr: &Cairo, a: Areas, f: &Frame) -> Result<(), cairo::Error> {
        let c = &self.config;
        for (i, word) in f.matches.iter().enumerate() {
            let y = 14.0 + i as f64 * ROW;
            let chosen = i == f.chosen;
            if chosen {
                // The chosen row opens onto the page, like a thumb index.
                source(cr, c.bg);
                cr.rectangle(a.index(), y, INDEX_WIDTH, ROW);
                cr.fill()?;
            }
            let mut p = self.paragraph(Small);
            p.span(word, Small, if chosen { c.text } else { c.muted });
            let layout = p.layout(None);
            layout.set_width(((INDEX_WIDTH - 28.0) * SCALE as f64) as i32);
            layout.set_ellipsize(pango::EllipsizeMode::End);
            layout.set_single_paragraph_mode(true);
            cr.move_to(a.index() + 14.0, y + (ROW - size(&layout).1) / 2.0);
            pangocairo::functions::show_layout(cr, &layout);
        }
        Ok(())
    }

    fn draw_entry(&self, cr: &Cairo, a: Areas, f: &Frame, e: &mut Entry) -> Result<(), cairo::Error> {
        let view = a.body();
        e.extend(self, |e| e.height > f.scroll + view);
        cr.save()?;
        cr.rectangle(0.0, HEADER - 2.0, a.index(), view + 2.0);
        cr.clip();
        for (i, b) in e.blocks.iter().enumerate() {
            let y = HEADER + b.y - f.scroll;
            if y + b.height < HEADER || y > HEADER + view {
                continue;
            }
            if let Some((_, l)) = f.active.filter(|l| l.0 == i) {
                source(cr, self.config.raised);
                highlight(cr, &b.layout, PAD + b.x, y, &b.links[l])?;
            }
            if let Some(n) = &b.number {
                let drop = (b.layout.baseline() - n.baseline()) as f64 / SCALE as f64;
                cr.move_to(PAD + b.x - INDENT, y + drop);
                pangocairo::functions::show_layout(cr, n);
            }
            cr.move_to(PAD + b.x, y);
            pangocairo::functions::show_layout(cr, &b.layout);
        }
        // Fade out whatever continues below the fold.
        if e.height > f.scroll + view {
            let bottom = HEADER + view;
            let fade = cairo::LinearGradient::new(0.0, bottom - 26.0, 0.0, bottom);
            let Color(r, g, b) = self.config.bg;
            fade.add_color_stop_rgba(0.0, r, g, b, 0.0);
            fade.add_color_stop_rgba(1.0, r, g, b, 1.0);
            cr.set_source(&fade)?;
            cr.rectangle(0.0, bottom - 26.0, a.index(), 26.0);
            cr.fill()?;
        }
        cr.restore()
    }

    fn draw_footer(&self, cr: &Cairo, a: Areas, f: &Frame, e: &Entry) -> Result<(), cairo::Error> {
        let here = f.section.or_else(|| e.section_at(f.scroll, a.body()));
        for (_, x, layout) in self.footer(e, here) {
            cr.move_to(x, a.height - FOOTER + (FOOTER - size(&layout).1) / 2.0);
            pangocairo::functions::show_layout(cr, &layout);
        }
        Ok(())
    }

    /// Section names with their shortcut letter underlined, left to right.
    fn footer(&self, e: &Entry, here: Option<Section>) -> Vec<(Section, f64, Layout)> {
        let mut x = PAD;
        let mut out = Vec::new();
        for &(section, _) in &e.sections {
            let mut p = self.paragraph(Small);
            p.span(section.name(), Small, if here == Some(section) { self.config.text } else { self.config.muted });
            p.attribute(0, 1, AttrInt::new_underline(pango::Underline::Single));
            let layout = p.layout(None);
            let width = size(&layout).0;
            out.push((section, x, layout));
            x += width + 20.0;
        }
        out
    }

    pub fn footer_at(&self, a: Areas, e: &Entry, x: f64, y: f64) -> Option<Section> {
        if y < a.height - FOOTER || x >= a.index() {
            return None;
        }
        self.footer(e, None).into_iter().find(|(_, left, l)| (left - 10.0..left + size(l).0 + 10.0).contains(&x)).map(|f| f.0)
    }
}

/// Fills behind a link, which may wrap over several lines.
fn highlight(cr: &Cairo, layout: &Layout, x: f64, y: f64, link: &Link) -> Result<(), cairo::Error> {
    let unit = SCALE as f64;
    let mut lines = layout.iter();
    loop {
        if let Some(line) = lines.line_readonly() {
            let (from, to) = (line.start_index() as usize, (line.start_index() + line.length()) as usize);
            if link.start < to && link.end > from {
                let (_, extents) = lines.line_extents();
                for pair in line.x_ranges(link.start.max(from) as i32, link.end.min(to) as i32).chunks(2) {
                    let (left, right) = (pair[0] as f64 / unit, pair[1] as f64 / unit);
                    rounded(cr, x + left - 2.0, y + extents.y() as f64 / unit, right - left + 4.0, extents.height() as f64 / unit, 3.0);
                    cr.fill()?;
                }
            }
        }
        if !lines.next_line() {
            return Ok(());
        }
    }
}

fn source(cr: &Cairo, Color(r, g, b): Color) {
    cr.set_source_rgb(r, g, b);
}

fn blend(a: Color, b: Color, t: f64) -> Color {
    let mix = |a: f64, b: f64| a + (b - a) * t;
    Color(mix(a.0, b.0), mix(a.1, b.1), mix(a.2, b.2))
}

fn rounded(cr: &Cairo, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    cr.new_path();
    cr.arc(x + w - r, y + r, r, -PI / 2.0, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, PI / 2.0);
    cr.arc(x + r, y + h - r, r, PI / 2.0, PI);
    cr.arc(x + r, y + r, r, PI, PI * 1.5);
    cr.close_path();
}
