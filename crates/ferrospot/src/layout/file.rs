//! The station default from the node config (#426 part B6b):
//! `[dashboard] default_layout = "<path>"`, a file made with *Export layout*
//! (or a bare layout document), so a clean deployment starts with a chosen
//! layout.
//!
//! The file is read when FerroSpot starts and after each apply, never per
//! request (NFR-1). A file that can't be used is logged once, reported on
//! System health (`/api/v1/health`'s `default_layout`) and skipped: the
//! built-in layout is used instead, and the hotspot always starts.
//! A default an admin sets in the web app (`default.json`) comes first.

use std::io::Read as _;
use std::path::Path;

use serde::Serialize;
use serde_json::{Value, json};

use super::{Doc, VERSION, parse};

/// Largest file read (B6-12); an export of a full layout is a few KB.
pub const FILE_LIMIT: u64 = 64 * 1024;
/// The `kind` of an export's wrapper (B6-7).
pub const KIND: &str = "ferrospot-layout";

/// Why the configured file isn't used (B6-29), as the API names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Problem {
    NotFound,
    Unreadable,
    NotLayout,
    Newer,
    Damaged,
}

impl Problem {
    /// For the log line.
    const fn says(self) -> &'static str {
        match self {
            Self::NotFound => "file not found",
            Self::Unreadable => "can't be read",
            Self::NotLayout => "not a FerroSpot layout",
            Self::Newer => "from a newer FerroSpot",
            Self::Damaged => "damaged",
        }
    }
}

/// `[dashboard] default_layout`, as last read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum FileDefault {
    /// The key isn't set.
    #[default]
    Unset,
    Used {
        path: String,
        doc: Box<Doc>,
    },
    Bad {
        path: String,
        problem: Problem,
    },
}

impl FileDefault {
    /// The configured path, when the key is set.
    pub fn path(&self) -> Option<&str> {
        match self {
            Self::Unset => None,
            Self::Used { path, .. } | Self::Bad { path, .. } => Some(path),
        }
    }

    /// The file's layout, when it is used.
    pub fn doc(&self) -> Option<&Doc> {
        match self {
            Self::Used { doc, .. } => Some(doc.as_ref()),
            _ => None,
        }
    }

    /// Why the file isn't used, when the key is set and it isn't.
    pub const fn problem(&self) -> Option<Problem> {
        match self {
            Self::Bad { problem, .. } => Some(*problem),
            _ => None,
        }
    }

    /// System health's `default_layout` (`{"problem", "path"}`) while the
    /// file isn't used; viewers get it without the path.
    pub fn health(&self) -> Option<Value> {
        match self {
            Self::Bad { path, problem } => Some(json!({ "problem": problem, "path": path })),
            _ => None,
        }
    }
}

/// A layout file's text (B6-12): an export (`kind` and `layout`) or a bare
/// layout document, of a version this build reads, passing [`parse`].
pub fn parse_file(bytes: &[u8]) -> Result<Doc, Problem> {
    if bytes.len() as u64 > FILE_LIMIT {
        return Err(Problem::NotLayout);
    }
    let value: Value = serde_json::from_slice(bytes).map_err(|_| Problem::NotLayout)?;
    let body = match value.get("kind") {
        Some(Value::String(k)) if k == KIND => value.get("layout").cloned().unwrap_or_default(),
        Some(_) => return Err(Problem::NotLayout),
        None => value,
    };
    match body.get("version") {
        Some(Value::Number(n)) if n.as_u64().is_some_and(|v| v > VERSION) => {
            return Err(Problem::Newer);
        }
        Some(Value::Number(_)) => {}
        _ => return Err(Problem::NotLayout),
    }
    parse(body).map_err(|_| Problem::Damaged)
}

/// Read the file at `path`. A path that isn't absolute and plain (no `.`
/// or `..` parts) can't be read.
pub fn load(path: &str) -> Result<Doc, Problem> {
    if !ferrospot_config::is_tls_path(path) {
        return Err(Problem::Unreadable);
    }
    let file = std::fs::File::open(Path::new(path)).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => Problem::NotFound,
        _ => Problem::Unreadable,
    })?;
    let mut bytes = Vec::new();
    file.take(FILE_LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Problem::Unreadable)?;
    parse_file(&bytes)
}

/// The key's value read: `Unset` without one. Logs a file it can't use,
/// with the path and the reason (B6-29), and one it starts to use.
pub fn read(path: Option<&str>) -> FileDefault {
    let Some(path) = path else {
        return FileDefault::Unset;
    };
    match load(path) {
        Ok(doc) => {
            tracing::info!(file = path, "dashboard default layout from the config");
            FileDefault::Used {
                path: path.into(),
                doc: Box::new(doc),
            }
        }
        Err(problem) => {
            tracing::warn!(
                file = path,
                reason = problem.says(),
                "not using the configured default dashboard layout ([dashboard] default_layout); the built-in layout is the default"
            );
            FileDefault::Bad {
                path: path.into(),
                problem,
            }
        }
    }
}
