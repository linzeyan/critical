use std::collections::BTreeMap;

use critical_core::{Design, SiteId, share};
use serde::{Deserialize, Serialize};

pub const STORAGE_KEY: &str = "critical";
pub const PUBLIC_URL: &str = "https://linzeyan.github.io/critical/";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SavedDesign {
    pub name: String,
    pub site: String,
    pub json: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Store {
    pub drafts: BTreeMap<String, String>,
    pub saves: Vec<SavedDesign>,
    pub stars: BTreeMap<String, u8>,
    pub best_cost: BTreeMap<String, f64>,
    pub last_site: Option<String>,
    #[serde(default)]
    pub tools_hidden: Option<bool>,
    #[serde(default)]
    pub inspector_hidden: Option<bool>,
}

pub const NARROW_WIDTH: f32 = 760.0;

impl Store {
    pub fn load(storage: Option<&dyn eframe::Storage>) -> Store {
        storage
            .and_then(|s| s.get_string(STORAGE_KEY))
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, storage: &mut dyn eframe::Storage) {
        if let Ok(text) = serde_json::to_string(self) {
            storage.set_string(STORAGE_KEY, text);
        }
    }

    pub fn tools_open(&self, width: f32) -> bool {
        !self.tools_hidden.unwrap_or(width < NARROW_WIDTH)
    }

    pub fn inspector_open(&self, width: f32) -> bool {
        !self.inspector_hidden.unwrap_or(width < NARROW_WIDTH)
    }

    pub fn draft(&self, site: SiteId) -> Option<Design> {
        let json = self.drafts.get(site.key())?;
        let design = share::from_json(json).ok()?;
        (design.site == site).then_some(design)
    }

    pub fn set_draft(&mut self, design: &Design) {
        self.drafts
            .insert(design.site.key().to_string(), share::to_json(design));
    }

    pub fn record(&mut self, site: SiteId, stars: u8, cost: f64) {
        let key = site.key().to_string();
        let best = self.stars.entry(key.clone()).or_insert(0);
        *best = (*best).max(stars);
        if stars > 0 {
            let c = self.best_cost.entry(key).or_insert(f64::INFINITY);
            *c = c.min(cost);
        }
    }

    pub fn stars(&self, site: SiteId) -> u8 {
        self.stars.get(site.key()).copied().unwrap_or(0)
    }

    pub fn save_as(&mut self, name: &str, design: &Design) {
        let entry = SavedDesign {
            name: name.to_string(),
            site: design.site.key().to_string(),
            json: share::to_json(design),
        };
        if let Some(existing) = self.saves.iter_mut().find(|s| s.name == entry.name) {
            *existing = entry;
        } else {
            self.saves.push(entry);
        }
    }
}

pub fn star_text(stars: u8) -> String {
    (0..3).map(|i| if i < stars { '★' } else { '☆' }).collect()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn persistence_path() -> Option<std::path::PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME")
                .or_else(|| std::env::var_os("USERPROFILE"))
                .map(|h| std::path::PathBuf::from(h).join(".local").join("share"))
        })?;
    Some(data.join("critical").join("app.ron"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use critical_core::Stock;

    #[test]
    fn drafts_and_saves_survive_a_round_trip_through_json() {
        let site = SiteId::Valley.site();
        let mut d = Design::new(&site);
        d.add_member(0, 1, Stock::DEFAULT).unwrap();
        let mut store = Store::default();
        store.set_draft(&d);
        store.save_as("我的第一座橋", &d);
        store.save_as("我的第一座橋", &d);
        store.record(SiteId::Valley, 2, 150_000.0);
        store.record(SiteId::Valley, 1, 170_000.0);
        let text = serde_json::to_string(&store).unwrap();
        let back: Store = serde_json::from_str(&text).unwrap();
        assert_eq!(back.draft(SiteId::Valley), Some(d));
        assert_eq!(back.saves.len(), 1);
        assert_eq!(back.stars(SiteId::Valley), 2);
        assert_eq!(back.best_cost["valley"], 150_000.0);
    }

    #[test]
    fn star_text_has_three_slots() {
        assert_eq!(star_text(0), "☆☆☆");
        assert_eq!(star_text(2), "★★☆");
    }
}
