use critical_core::store::{STORAGE_KEY, Store, damaged_name};

pub fn load(storage: Option<&dyn eframe::Storage>) -> Option<Store> {
    let text = storage.and_then(|s| s.get_string(STORAGE_KEY));
    text.map_or_else(|| Some(Store::default()), |text| Store::parse(&text))
}

pub fn set_aside(storage: &mut dyn eframe::Storage) {
    let now = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH);
    let key = damaged_name(STORAGE_KEY, now.map_or(0, |t| t.as_secs()));
    if let Some(text) = storage.get_string(STORAGE_KEY) {
        storage.remove_string(STORAGE_KEY);
        storage.set_string(&key, text);
    }
}

pub fn save(store: &Store, storage: &mut dyn eframe::Storage) {
    if let Ok(text) = serde_json::to_string(store) {
        storage.set_string(STORAGE_KEY, text);
    }
}
