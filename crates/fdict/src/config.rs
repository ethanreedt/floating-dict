//! `~/.config/fdict/config`: `key = value` lines. Every key is optional.

use std::{fs, path::PathBuf};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Color(pub f64, pub f64, pub f64);

const fn rgb(hex: u32) -> Color {
    Color(
        ((hex >> 16) & 255) as f64 / 255.0,
        ((hex >> 8) & 255) as f64 / 255.0,
        (hex & 255) as f64 / 255.0,
    )
}

/// The smallest window that still reads comfortably.
pub const MIN_SIZE: (u32, u32) = (320, 240);

#[derive(Clone, PartialEq, Debug)]
pub struct Config {
    pub width: u32,
    pub height: u32,
    pub radius: f64,
    pub font: String,
    /// Body text size in points. Everything else scales from it.
    pub size: f64,
    pub bg: Color,
    /// Behind the note that explains a link.
    pub card: Color,
    pub raised: Color,
    pub line: Color,
    pub text: Color,
    pub muted: Color,
    pub link: Color,
    pub caret: Color,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            width: 460,
            height: 690,
            radius: 12.0,
            font: "EB Garamond, serif".into(),
            size: 13.5,
            bg: rgb(0xf7efda),
            card: rgb(0xfffbf0),
            raised: rgb(0xe3d4ab),
            line: rgb(0xcbb98c),
            text: rgb(0x2a2118),
            muted: rgb(0x6b5a45),
            link: rgb(0x1f4f7a),
            caret: rgb(0x8c2f39),
        }
    }
}

impl Config {
    fn dark(self) -> Self {
        Config {
            bg: rgb(0x18232b),
            card: rgb(0x22313b),
            raised: rgb(0x2a3c47),
            line: rgb(0x2f414d),
            text: rgb(0xe2e9ea),
            muted: rgb(0x8ba0a8),
            link: rgb(0xa6cfe4),
            caret: rgb(0xf0b85a),
            ..self
        }
    }

    pub fn load() -> Config {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"));
        let path = base.join("fdict/config");
        let Ok(text) = fs::read_to_string(&path) else { return Config::default() };
        let (config, bad) = Config::parse(&text);
        for line in bad {
            eprintln!("fdict: {}: ignoring line {line}", path.display());
        }
        config
    }

    /// The settings in `text`, and the numbers of lines that made no sense.
    fn parse(text: &str) -> (Config, Vec<usize>) {
        let mut c = Config::default();
        let settings: Vec<(usize, Option<(&str, &str)>)> = text
            .lines()
            .enumerate()
            .filter(|(_, l)| !l.trim().is_empty() && !l.trim().starts_with('#'))
            .map(|(n, l)| (n + 1, l.split_once('=').map(|(k, v)| (k.trim(), v.trim()))))
            .collect();
        // The theme goes first so single colours can override it.
        if settings.iter().any(|(_, s)| *s == Some(("theme", "dark"))) {
            c = c.dark();
        }
        let bad = settings.into_iter().filter(|(_, s)| s.and_then(|(k, v)| c.set(k, v)).is_none()).map(|(n, _)| n);
        let bad = bad.collect();
        (c, bad)
    }

    fn set(&mut self, key: &str, value: &str) -> Option<()> {
        let within = |lo: f64, hi: f64| value.parse().ok().filter(|v| (lo..=hi).contains(v));
        match key {
            "theme" => return matches!(value, "cream" | "dark").then_some(()),
            "width" => self.width = within(MIN_SIZE.0 as f64, 4000.0)? as u32,
            "height" => self.height = within(MIN_SIZE.1 as f64, 4000.0)? as u32,
            "radius" => self.radius = within(0.0, 60.0)?,
            "size" => self.size = within(6.0, 40.0)?,
            "font" => self.font = value.into(),
            _ => {
                let color = match key {
                    "bg" => &mut self.bg,
                    "card" => &mut self.card,
                    "raised" => &mut self.raised,
                    "line" => &mut self.line,
                    "text" => &mut self.text,
                    "muted" => &mut self.muted,
                    "link" => &mut self.link,
                    "caret" => &mut self.caret,
                    _ => return None,
                };
                let hex = value.strip_prefix('#').filter(|h| h.len() == 6)?;
                *color = rgb(u32::from_str_radix(hex, 16).ok()?);
            }
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_override_the_theme_in_any_order() {
        let (c, bad) = Config::parse("link = #ff0000\ntheme = dark\n# note\n\nwidth=800\n");
        assert_eq!((c.link, c.width, bad.len()), (rgb(0xff0000), 800, 0));
        assert_eq!(c.bg, Config::default().dark().bg);
    }

    #[test]
    fn reports_bad_lines_and_keeps_the_rest() {
        let (c, bad) = Config::parse("width = wide\nsize = 13\nnonsense\ncolour = #123456\nbg = red\n");
        assert_eq!((c.size, bad), (13.0, vec![1, 3, 4, 5]));
    }
}
