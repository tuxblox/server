//! Values that are deployed but not published.
//!
//! Source is public, so anything an operator would not put in a public file is read at
//! runtime from a directory outside the tree. A missing file is not an error: callers
//! fall back to a safe default, which for an exemption means nobody is exempt and for a
//! deployment table means only the one everybody already knows about.

#![allow(clippy::doc_markdown)]
#![allow(clippy::missing_errors_doc)]
#![allow(clippy::missing_panics_doc)]

use std::collections::BTreeMap;
use std::path::Path;

/// Keys read from one file. Lines are key = value, blank lines and lines starting with a
/// hash are ignored, and a value runs to the end of the line.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Settings {
    values: BTreeMap<String, String>,
}

impl Settings {
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let mut values = BTreeMap::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            // First separator only, so a value may contain one.
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            values.insert(key.trim().to_owned(), value.trim().to_owned());
        }
        Settings { values }
    }

    /// The file if it is there, empty if it is not. An unreadable file reads as empty too:
    /// a deployment that cannot read its own private directory must still serve.
    #[must_use]
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path).map_or_else(|_| Settings::default(), |t| Settings::parse(&t))
    }

    #[must_use]
    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    /// Every value for keys of the form prefix.n.field, grouped by n and ordered by it.
    /// This is how a table of several entries is expressed in a flat file.
    #[must_use]
    pub fn group(&self, prefix: &str) -> Vec<BTreeMap<String, String>> {
        let head = format!("{prefix}.");
        let mut by_index: BTreeMap<u64, BTreeMap<String, String>> = BTreeMap::new();
        for (key, value) in &self.values {
            let Some(rest) = key.strip_prefix(&head) else {
                continue;
            };
            let Some((index, field)) = rest.split_once('.') else {
                continue;
            };
            let Ok(index) = index.parse::<u64>() else {
                continue;
            };
            by_index
                .entry(index)
                .or_default()
                .insert(field.to_owned(), value.clone());
        }
        by_index.into_values().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_file_reads_as_empty_rather_than_failing() {
        let s = Settings::load(Path::new("/nonexistent/private/geo.conf"));
        assert!(s.is_empty());
        assert_eq!(s.get("exempt_requester"), None);
    }

    #[test]
    fn a_key_and_value_round_trip() {
        let s = Settings::parse("exempt_requester = 192.0.2.1\n");
        assert_eq!(s.get("exempt_requester"), Some("192.0.2.1"));
    }

    #[test]
    fn whitespace_around_the_separator_does_not_matter() {
        for text in ["a=1", "a = 1", "  a   =   1  ", "a =1"] {
            assert_eq!(
                Settings::parse(text).get("a"),
                Some("1"),
                "failed on {text:?}"
            );
        }
    }

    #[test]
    fn comments_and_blank_lines_are_skipped() {
        let s = Settings::parse("# a comment\n\n  # indented\na = 1\n");
        assert_eq!(s.get("a"), Some("1"));
        assert_eq!(s.get("#"), None);
    }

    #[test]
    fn a_value_may_contain_the_separator() {
        // A host and port, or a URL, must survive.
        assert_eq!(
            Settings::parse("addr = host:9002=x").get("addr"),
            Some("host:9002=x")
        );
    }

    #[test]
    fn a_line_without_a_separator_is_ignored_rather_than_half_read() {
        let s = Settings::parse("not a setting\na = 1\n");
        assert_eq!(s.get("a"), Some("1"));
        assert_eq!(s.get("not a setting"), None);
    }

    #[test]
    fn a_later_line_wins_so_a_file_can_be_appended_to() {
        assert_eq!(Settings::parse("a = 1\na = 2\n").get("a"), Some("2"));
    }

    #[test]
    fn a_numbered_group_comes_back_in_order() {
        let s = Settings::parse(
            "instance.1.name = dev1\n\
             instance.1.setup_port = 9001\n\
             instance.0.name = dev0\n\
             instance.0.setup_port = 7015\n",
        );
        let group = s.group("instance");
        assert_eq!(group.len(), 2);
        assert_eq!(group[0]["name"], "dev0");
        assert_eq!(group[1]["name"], "dev1");
        assert_eq!(group[1]["setup_port"], "9001");
    }

    #[test]
    fn a_group_that_is_not_in_the_file_is_empty_not_an_error() {
        assert_eq!(Settings::parse("a = 1\n").group("instance"), vec![]);
    }
}
