//! Keys renamed since an earlier release, and the edit that renames them in
//! a config document (#841): an image update must not need a hand edit
//! (NFR-12). The hotspot renames them in the stored file when it starts, and
//! in a config sent to the API (a page opened before the update).
//!
//! Only the key's own text changes: its value, comments, order and layout
//! stay as they were. A table that has both names isn't changed; the config
//! is then refused with a line that names both ([`renamed`]).

use std::ops::Range;

use toml_edit::Document;

/// `[table] old` is now `[table] new`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rename {
    pub table: &'static str,
    pub old: &'static str,
    pub new: &'static str,
}

/// Every renamed key, oldest first.
pub const RENAMED: &[Rename] = &[
    Rename {
        table: "ysf",
        old: "startup",
        new: "default_link",
    },
    Rename {
        table: "dstar",
        old: "startup",
        new: "default_link",
    },
];

impl std::fmt::Display for Rename {
    /// `ysf.startup → ysf.default_link`: names keys, never values.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self { table, old, new } = self;
        write!(f, "{table}.{old} → {table}.{new}")
    }
}

/// The rename whose old key is `path` (`ysf.startup`), for the line that
/// refuses a config still using it.
#[must_use]
pub fn renamed(path: &str) -> Option<&'static Rename> {
    RENAMED
        .iter()
        .find(|r| path.split_once('.') == Some((r.table, r.old)))
}

/// `text` with every old key of [`RENAMED`] renamed in place, and the
/// renames made, in file order. `None` when there is nothing to rename, when
/// `text` isn't TOML, or when a table has both names (that table is left for
/// the config check to refuse).
#[must_use]
pub fn migrate(text: &str) -> Option<(String, Vec<Rename>)> {
    let doc = Document::parse(text).ok()?;
    let mut found: Vec<(Range<usize>, Rename)> = RENAMED
        .iter()
        .filter_map(|r| {
            let table = doc.get(r.table)?.as_table_like()?;
            if table.contains_key(r.new) {
                return None;
            }
            Some((table.key(r.old)?.span()?, *r))
        })
        .collect();
    // Only a key written as itself, bare or quoted, is replaced.
    if found.is_empty()
        || !found.iter().all(|(span, r)| {
            text.get(span.clone()).map(|k| k.trim_matches(['"', '\''])) == Some(r.old)
        })
    {
        return None;
    }
    found.sort_by_key(|(span, _)| span.start);
    let mut out = text.to_owned();
    for (span, r) in found.iter().rev() {
        out.replace_range(span.clone(), r.new);
    }
    let renames: Vec<Rename> = found.into_iter().map(|(_, r)| r).collect();
    (same_but_renamed(text, &out, &renames)).then_some((out, renames))
}

/// Whether `after` reads as `before` with exactly `renames` made.
fn same_but_renamed(before: &str, after: &str, renames: &[Rename]) -> bool {
    let (Ok(mut want), Ok(got)) = (before.parse::<toml::Table>(), after.parse::<toml::Table>())
    else {
        return false;
    };
    for r in renames {
        let Some(table) = want.get_mut(r.table).and_then(toml::Value::as_table_mut) else {
            return false;
        };
        let Some(value) = table.remove(r.old) else {
            return false;
        };
        table.insert(r.new.to_owned(), value);
    }
    want == got
}

#[cfg(test)]
mod tests {

    /// The round-trip check refuses texts that don't read as the original
    /// with exactly those keys renamed.
    #[test]
    fn the_round_trip_check_refuses_anything_else() {
        let ysf = RENAMED[0];
        let before = "[ysf]\nstartup = \"A\"\n";
        assert!(same_but_renamed(
            before,
            "[ysf]\ndefault_link = \"A\"\n",
            &[ysf]
        ));
        // Either text not TOML.
        assert!(!same_but_renamed("[ysf", "[ysf]\n", &[ysf]));
        assert!(!same_but_renamed(before, "[ysf", &[ysf]));
        // The table isn't there, or isn't a table.
        assert!(!same_but_renamed("ysf = 1\n", "ysf = 1\n", &[ysf]));
        assert!(!same_but_renamed("[dstar]\n", "[dstar]\n", &[ysf]));
        // The old key isn't in it.
        assert!(!same_but_renamed(
            "[ysf]\n",
            "[ysf]\ndefault_link = \"A\"\n",
            &[ysf]
        ));
        // The value changed on the way.
        assert!(!same_but_renamed(
            before,
            "[ysf]\ndefault_link = \"B\"\n",
            &[ysf]
        ));
    }
    use super::*;

    const EXAMPLE: &str = include_str!("../../../examples/ferrospot.toml");

    fn names(renames: &[Rename]) -> Vec<String> {
        renames.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn ysf_alone_is_renamed_in_place_with_its_comments() {
        let text = "# My hotspot\n[ysf]\nenabled = true\n# where it starts\n\
                    startup   = \"US-KCWide\"  # the club's\nrevert = true\n";
        let (out, renames) = migrate(text).unwrap();
        assert_eq!(
            out,
            "# My hotspot\n[ysf]\nenabled = true\n# where it starts\n\
             default_link   = \"US-KCWide\"  # the club's\nrevert = true\n"
        );
        assert_eq!(names(&renames), ["ysf.startup → ysf.default_link"]);
        // Done once: nothing left to rename.
        assert_eq!(migrate(&out), None);
    }

    #[test]
    fn dstar_alone_and_both_tables_are_renamed() {
        let (out, renames) = migrate("[dstar]\nstartup = \"XRF757 C\"\n").unwrap();
        assert_eq!(out, "[dstar]\ndefault_link = \"XRF757 C\"\n");
        assert_eq!(names(&renames), ["dstar.startup → dstar.default_link"]);

        let text = "[dstar]\nstartup = \"XRF757 C\"\n\n[ysf]\nstartup = \"FCS00290\"\n";
        let (out, renames) = migrate(text).unwrap();
        assert_eq!(
            out,
            "[dstar]\ndefault_link = \"XRF757 C\"\n\n[ysf]\ndefault_link = \"FCS00290\"\n"
        );
        // In file order.
        assert_eq!(
            names(&renames),
            [
                "dstar.startup → dstar.default_link",
                "ysf.startup → ysf.default_link"
            ]
        );
    }

    #[test]
    fn nothing_to_rename_is_none() {
        for text in [
            "",
            "[ysf]\nenabled = true\n",
            "[ysf]\ndefault_link = \"US-KCWide\"\n",
            // Another table's `startup` isn't renamed.
            "[m17]\nstartup = \"M17-M17\"\n",
            "[station]\ncallsign = \"N0CALL\"\n",
            // Not TOML, or `ysf` not a table: left for the config check.
            "[ysf\nstartup = \"US-KCWide\"\n",
            "ysf = 1\n",
        ] {
            assert_eq!(migrate(text), None, "{text:?}");
        }
    }

    /// A table with both names is left as it is, and the config check names
    /// both ([`crate::diagnostic`]); the other table is still renamed.
    #[test]
    fn a_table_with_both_names_is_left_alone() {
        let both = "[ysf]\nstartup = \"FCS00290\"\ndefault_link = \"US-KCWide\"\n";
        assert_eq!(migrate(both), None);
        let text = format!("{both}[dstar]\nstartup = \"XRF757 C\"\n");
        let (out, renames) = migrate(&text).unwrap();
        assert_eq!(out, format!("{both}[dstar]\ndefault_link = \"XRF757 C\"\n"));
        assert_eq!(names(&renames), ["dstar.startup → dstar.default_link"]);
    }

    /// What the config check says about an old key left in a document:
    /// both names in one table, or the old one alone (not migrated yet).
    #[test]
    fn a_leftover_old_key_is_refused_naming_both_keys() {
        let check = |ysf: &str| {
            let text = EXAMPLE.replacen("# default_link = \"FCS00120\"", ysf, 1);
            let err = crate::load_toml(&text).unwrap_err();
            let d = err.diagnostics(&text).errors.remove(0);
            (d.path, d.message, d.hint.unwrap())
        };
        assert_eq!(
            check("startup = \"FCS00290\"\ndefault_link = \"US-KCWide\""),
            (
                "ysf.startup".to_owned(),
                "[ysf] has both `startup` (the old name) and `default_link`".to_owned(),
                "Keep `default_link` and remove the `startup` line.".to_owned()
            )
        );
        assert_eq!(
            check("startup = \"FCS00290\""),
            (
                "ysf.startup".to_owned(),
                "`startup` is the old name of `default_link`".to_owned(),
                "Rename it `default_link`.".to_owned()
            )
        );
        // Any other unknown key keeps the usual answer.
        assert!(check("startups = 1").1.starts_with("unknown field"));
    }

    #[test]
    fn dotted_quoted_and_inline_keys_are_renamed() {
        let cases = [
            (
                "ysf.startup = \"US-KCWide\"\nysf.enabled = true\n",
                "ysf.default_link = \"US-KCWide\"\nysf.enabled = true\n",
            ),
            (
                "[ysf]\n\"startup\" = \"US-KCWide\"\n",
                "[ysf]\ndefault_link = \"US-KCWide\"\n",
            ),
            (
                "dstar = { enabled = true, startup = \"XRF757 C\" }\n",
                "dstar = { enabled = true, default_link = \"XRF757 C\" }\n",
            ),
        ];
        for (text, want) in cases {
            assert_eq!(
                migrate(text).map(|(t, _)| t).as_deref(),
                Some(want),
                "{text:?}"
            );
        }
    }

    #[test]
    fn a_migrated_example_loads() {
        let example =
            EXAMPLE.replacen("# default_link = \"FCS00120\"", "startup = \"FCS00120\"", 1);
        assert!(crate::load_toml(&example).is_err());
        let (out, _) = migrate(&example).unwrap();
        let config = crate::load_toml(&out).unwrap();
        assert_eq!(config.ysf.default_link.as_deref(), Some("FCS00120"));
    }

    #[test]
    fn renamed_finds_old_paths_only() {
        assert_eq!(renamed("ysf.startup"), Some(&RENAMED[0]));
        assert_eq!(renamed("dstar.startup"), Some(&RENAMED[1]));
        assert_eq!(renamed("ysf.default_link"), None);
        assert_eq!(renamed("m17.startup"), None);
        assert_eq!(renamed("startup"), None);
    }
}
