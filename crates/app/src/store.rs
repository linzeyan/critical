use critical_core::store::{STORAGE_KEY, Store};

pub fn load(storage: Option<&dyn eframe::Storage>) -> Store {
    storage
        .and_then(|s| s.get_string(STORAGE_KEY))
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save(store: &Store, storage: &mut dyn eframe::Storage) {
    if let Ok(text) = serde_json::to_string(store) {
        storage.set_string(STORAGE_KEY, text);
    }
}
