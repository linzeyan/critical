use std::collections::BTreeMap;
#[cfg(not(target_arch = "wasm32"))]
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::{Design, SiteId, share};
use serde::{Deserialize, Serialize};

pub const STORAGE_KEY: &str = "critical";
pub const PUBLIC_URL: &str = "https://linzeyan.github.io/critical/";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SavedDesign {
    pub name: String,
    pub site: String,
    #[serde(alias = "json")]
    pub code: String,
}

impl SavedDesign {
    pub fn design(&self) -> Option<Design> {
        share::decode(&self.code).ok()
    }
}

pub const STORE_BUDGET: usize = 2_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoreFull;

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
    #[serde(default)]
    pub demolition: BTreeMap<String, u32>,
}

pub const NARROW_WIDTH: f32 = 760.0;

impl Store {
    pub fn parse(text: &str) -> Option<Store> {
        serde_json::from_str(text).ok()
    }

    pub fn tools_open(&self, width: f32) -> bool {
        !self.tools_hidden.unwrap_or(width < NARROW_WIDTH)
    }

    pub fn inspector_open(&self, width: f32) -> bool {
        !self.inspector_hidden.unwrap_or(width < NARROW_WIDTH)
    }

    pub fn draft(&self, site: SiteId) -> Option<Design> {
        let code = self.drafts.get(site.key())?;
        let design = share::decode(code).ok()?;
        (design.site == site).then_some(design)
    }

    pub fn set_draft(&mut self, design: &Design) {
        self.drafts
            .insert(design.site.key().to_string(), share::encode(design));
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

    pub fn record_demolition(&mut self, site: SiteId, points: u32) {
        let best = self
            .demolition
            .entry(site.key().to_string())
            .or_insert(points);
        *best = (*best).min(points);
    }

    pub fn demolition_best(&self, site: SiteId) -> Option<u32> {
        self.demolition.get(site.key()).copied()
    }

    pub fn save_as(&mut self, name: &str, design: &Design) -> Result<(), StoreFull> {
        let entry = SavedDesign {
            name: name.to_string(),
            site: design.site.key().to_string(),
            code: share::encode(design),
        };
        let before = self.saves.clone();
        if let Some(existing) = self.saves.iter_mut().find(|s| s.name == entry.name) {
            *existing = entry;
        } else {
            self.saves.push(entry);
        }
        if self.size() > STORE_BUDGET {
            self.saves = before;
            return Err(StoreFull);
        }
        Ok(())
    }

    pub fn size(&self) -> usize {
        serde_json::to_string(self).map_or(usize::MAX, |text| text.len())
    }
}

pub const KEPT_BESIDE: &str = "以前的存檔打不開，已另外留一份，不會被蓋掉";

pub fn damaged_name(name: &str, seconds: u64) -> String {
    format!("{name}.damaged-{seconds}")
}

#[cfg(not(target_arch = "wasm32"))]
pub fn entries(path: &Path) -> Option<HashMap<String, String>> {
    ron::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn set_aside_damaged(path: &Path) -> Option<PathBuf> {
    let readable = |kv: HashMap<String, String>| {
        kv.get(STORAGE_KEY)
            .is_none_or(|text| Store::parse(text).is_some())
    };
    if !path.exists() || entries(path).is_some_and(readable) {
        return None;
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let name = path.file_name()?.to_str()?;
    let kept = path.with_file_name(damaged_name(name, now.ok()?.as_secs()));
    std::fs::rename(path, &kept).ok()?;
    Some(kept)
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

pub fn kept_message(kept: &Path) -> String {
    let short = home()
        .and_then(|h| Some(Path::new("~").join(kept.strip_prefix(h).ok()?)))
        .unwrap_or_else(|| kept.to_path_buf());
    format!("以前的存檔打不開，原檔留在：\n{}", short.display())
}

pub fn persistence_path() -> Option<PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| Some(home()?.join(".local").join("share")))?;
    Some(data.join("critical").join("app.ron"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Stock;

    #[test]
    fn drafts_and_saves_survive_a_round_trip_through_json() {
        let site = SiteId::Valley.site();
        let mut d = Design::new(&site);
        d.add_member(0, 1, Stock::DEFAULT).unwrap();
        let mut store = Store::default();
        store.set_draft(&d);
        store.save_as("我的第一座橋", &d).unwrap();
        store.save_as("我的第一座橋", &d).unwrap();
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
    fn demolition_keeps_the_fewest_points_and_old_saves_still_load() {
        let old = r#"{"drafts":{},"saves":[],"stars":{"creek":2},"best_cost":{},"last_site":null}"#;
        let mut store: Store = serde_json::from_str(old).expect("a save from v0.1.0 loads");
        assert_eq!(store.stars(SiteId::Creek), 2);
        assert_eq!(store.demolition_best(SiteId::Creek), None);
        store.record_demolition(SiteId::Creek, 5);
        store.record_demolition(SiteId::Creek, 3);
        store.record_demolition(SiteId::Creek, 4);
        let back: Store = serde_json::from_str(&serde_json::to_string(&store).unwrap()).unwrap();
        assert_eq!(back.demolition_best(SiteId::Creek), Some(3));
    }

    #[test]
    fn regression_fb20261231c_an_unreadable_save_file_is_set_aside_once_and_a_good_one_stays() {
        let dir = std::env::temp_dir().join(format!("critical-damaged-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("app.ron");
        let files = || std::fs::read_dir(&dir).unwrap().count();
        assert_eq!(set_aside_damaged(&path), None, "no file is a first start");

        let mut store = Store::default();
        store.record(SiteId::Creek, 3, 90_000.0);
        let file = |store: &str| {
            let kv = HashMap::from([
                ("window".to_string(), "(width: 1360)".to_string()),
                (STORAGE_KEY.to_string(), store.to_string()),
            ]);
            ron::ser::to_string_pretty(&kv, Default::default()).unwrap()
        };
        let good = file(&serde_json::to_string(&store).unwrap());
        std::fs::write(&path, &good).unwrap();
        assert_eq!(set_aside_damaged(&path), None);
        std::fs::write(&path, r#"{"window": "(width: 1360)"}"#).unwrap();
        assert_eq!(set_aside_damaged(&path), None, "nothing was saved yet");
        assert_eq!(files(), 1);

        let half = good.as_bytes()[..good.len() / 2].to_vec();
        for damaged in [
            half,
            file("{\"drafts\":").into_bytes(),
            vec![0xff, 0xfe, 0x00],
        ] {
            std::fs::write(&path, &damaged).unwrap();
            let kept = set_aside_damaged(&path).expect("the damaged file is set aside");
            assert!(
                !path.exists(),
                "nothing is left for the next save to replace"
            );
            assert_eq!(std::fs::read(&kept).unwrap(), damaged);
            let name = kept.file_name().unwrap().to_str().unwrap();
            assert!(name.starts_with("app.ron.damaged-"), "{name}");
            assert_eq!(set_aside_damaged(&path), None, "opening again");
            assert_eq!(files(), 1);
            std::fs::remove_file(kept).unwrap();
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn saves_and_drafts_written_as_json_before_still_open() {
        let site = SiteId::Valley.site();
        let mut d = Design::new(&site);
        d.add_member(0, 1, Stock::DEFAULT).unwrap();
        let json = serde_json::to_string(&share::to_json(&d)).unwrap();
        let old = format!(
            r#"{{"drafts":{{"valley":{json}}},"saves":[{{"name":"舊的","site":"valley","json":{json}}}],"stars":{{}},"best_cost":{{}},"last_site":null}}"#
        );
        let store: Store = serde_json::from_str(&old).expect("a store from v0.2.0 loads");
        assert_eq!(store.saves[0].design(), Some(d.clone()));
        assert_eq!(store.draft(SiteId::Valley), Some(d));
    }

    #[test]
    fn saves_are_compressed_and_a_full_store_refuses_new_ones_without_losing_any() {
        let big = crate::reference::at_the_limit();
        let json = share::to_json(&big).len();
        let code = share::encode(&big).len();
        assert!(code * 3 < json, "{code} vs {json}");
        let mut store = Store::default();
        store.set_draft(&big);
        store.record(SiteId::TwoSpan, 2, 400_000.0);
        store.save_as("第 0 座", &big).unwrap();
        let one = store.size();
        store.save_as("第 1 座", &big).unwrap();
        let entry = store.size() - one;
        let mut kept = (STORE_BUDGET - one) / entry - 3;
        store.saves.truncate(1);
        for i in 1..kept {
            let mut s = store.saves[0].clone();
            s.name = format!("第 {i} 座");
            store.saves.push(s);
        }
        while store.save_as(&format!("第 {kept} 座"), &big).is_ok() {
            kept += 1;
        }
        assert!(kept >= 500, "only {kept} saves of the biggest design fit");
        assert!(store.size() <= STORE_BUDGET);
        assert_eq!(store.saves.len(), kept);
        assert!(
            store.save_as("第 0 座", &big).is_ok(),
            "overwriting needs no room"
        );
        assert_eq!(store.draft(SiteId::TwoSpan), Some(big));
        assert_eq!(store.stars(SiteId::TwoSpan), 2);
    }
}
