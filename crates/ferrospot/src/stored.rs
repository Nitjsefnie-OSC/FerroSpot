//! The stored config file (`/config/ferrospot.toml`) as every reader takes
//! it: with the keys renamed since an earlier release renamed in memory
//! (#841, [`ferrospot_config::migrate`]). The file itself is never rewritten
//! here. The new names reach it only when the user saves (`PUT
//! /api/v1/config`, a link kept after restart), so an image that fails its
//! health check and is rolled back (decision 94) finds the file as the older
//! image wrote it.

use std::borrow::Cow;
use std::path::Path;

use ferrospot_config::Config;

/// `text` with the old keys renamed; `None` when there is nothing to rename.
pub fn renamed(text: &str) -> Option<String> {
    ferrospot_config::migrate::migrate(text).map(|(text, _)| text)
}

/// `text` with the old keys renamed, or as it was.
fn renamed_owned(text: String) -> String {
    renamed(&text).unwrap_or(text)
}

/// The text of the stored file's bytes, as an apply reads them to keep
/// secrets, comments and accepted IDs from it, with the old keys renamed.
/// `None` without a file or when it isn't UTF-8.
pub fn text_of(bytes: Option<&[u8]>) -> Option<Cow<'_, str>> {
    let text = std::str::from_utf8(bytes?).ok()?;
    Some(renamed(text).map_or(Cow::Borrowed(text), Cow::Owned))
}

/// The stored file at `path`, its old keys renamed.
pub fn read(path: &Path) -> std::io::Result<String> {
    std::fs::read_to_string(path).map(renamed_owned)
}

/// [`read`] for async handlers.
pub async fn read_async(path: &Path) -> std::io::Result<String> {
    tokio::fs::read_to_string(path).await.map(renamed_owned)
}

/// The stored config at `path`; `None` without a file or with one that
/// doesn't load.
pub fn config(path: &Path) -> Option<Config> {
    ferrospot_config::load_toml(&read(path).ok()?).ok()
}

#[cfg(test)]
mod tests;
