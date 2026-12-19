use std::collections::HashMap;
use std::io;
use std::path::Path;

use critical_core::store::{STORAGE_KEY, Store};

fn read(path: &Path) -> HashMap<String, String> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| ron::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn load(path: &Path) -> Store {
    read(path)
        .get(STORAGE_KEY)
        .and_then(|text| serde_json::from_str(text).ok())
        .unwrap_or_default()
}

pub fn save(path: &Path, store: &Store) -> io::Result<()> {
    let mut kv = read(path);
    kv.insert(STORAGE_KEY.to_string(), serde_json::to_string(store)?);
    let text = ron::ser::to_string_pretty(&kv, Default::default()).map_err(io::Error::other)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("ron.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use critical_core::{Design, SiteId};

    /// Both editions share one save file; the egui edition keeps its window and
    /// memory under other keys of the same RON map, and they must survive a
    /// save from the gpui edition.
    #[test]
    fn a_save_keeps_what_the_egui_edition_wrote_beside_it() {
        let dir = std::env::temp_dir().join(format!("critical-persist-{}", std::process::id()));
        let path = dir.join("app.ron");
        let mut kv = HashMap::new();
        kv.insert("window".to_string(), "(width: 1360)".to_string());
        kv.insert("egui".to_string(), "{}".to_string());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            &path,
            ron::ser::to_string_pretty(&kv, Default::default()).unwrap(),
        )
        .unwrap();

        let mut store = load(&path);
        assert_eq!(store, Store::default());
        let site = SiteId::Valley.site();
        store.set_draft(&Design::new(&site));
        store.last_site = Some(SiteId::Valley.key().to_string());
        save(&path, &store).unwrap();

        let back = read(&path);
        assert_eq!(
            back.get("window").map(String::as_str),
            Some("(width: 1360)")
        );
        assert_eq!(back.get("egui").map(String::as_str), Some("{}"));
        assert_eq!(load(&path), store);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
