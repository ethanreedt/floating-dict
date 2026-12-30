//! Everything `fdict` and `fdict-build` must agree on: the dictionary file
//! format, how headwords are folded into search keys, and the entry markup.

pub mod dict;
pub mod fold;
pub mod markup;

pub use dict::{Dict, Record};
pub use fold::fold;

use std::path::PathBuf;

/// `$XDG_DATA_HOME/fdict/en.fdict`, falling back to `~/.local/share`.
pub fn default_dict_path() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share"));
    base.join("fdict/en.fdict")
}
