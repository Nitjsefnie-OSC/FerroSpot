use super::*;
use crate::apply::tests::{EXAMPLE, TempLayout};

const OLD: &str = "[ysf]\nstartup = \"FCS00120\" # the club's\n";
const NEW: &str = "[ysf]\ndefault_link = \"FCS00120\" # the club's\n";

#[test]
fn old_keys_are_renamed_in_memory() {
    assert_eq!(renamed(OLD).as_deref(), Some(NEW));
    assert_eq!(renamed(NEW), None);
    // Bytes as an apply reads them: borrowed when nothing changes.
    assert_eq!(text_of(Some(OLD.as_bytes())).as_deref(), Some(NEW));
    assert!(matches!(
        text_of(Some(NEW.as_bytes())),
        Some(Cow::Borrowed(NEW))
    ));
    assert_eq!(text_of(None), None);
    assert_eq!(text_of(Some(b"\xff")), None);
}

/// The file is read with the new names and never written.
#[tokio::test]
async fn the_stored_file_is_read_renamed_and_left_as_it_is() {
    let t = TempLayout::new("stored-read");
    let path = &t.paths.config;
    assert!(read(path).is_err());
    assert!(read_async(path).await.is_err());
    assert!(config(path).is_none());

    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let old = EXAMPLE.replacen("# default_link = \"FCS00120\"", "startup = \"FCS00120\"", 1);
    std::fs::write(path, &old).unwrap();
    let want = renamed(&old).unwrap();
    assert_eq!(read(path).unwrap(), want);
    assert_eq!(read_async(path).await.unwrap(), want);
    let loaded = config(path).unwrap();
    assert_eq!(loaded.ysf.default_link.as_deref(), Some("FCS00120"));
    assert_eq!(std::fs::read_to_string(path).unwrap(), old);

    // A file with nothing to rename is read as it is; one that doesn't load
    // is no config.
    std::fs::write(path, EXAMPLE).unwrap();
    assert_eq!(read(path).unwrap(), EXAMPLE);
    std::fs::write(path, "[station").unwrap();
    assert!(config(path).is_none());
}
