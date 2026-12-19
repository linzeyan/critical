use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString};
use gpui_component::{IconName, IconNamed as _};

pub struct Icons;

impl AssetSource for Icons {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let svg: &'static [u8] = if IconName::Check.path() == path {
            include_bytes!("../assets/icons/check.svg")
        } else if IconName::Minus.path() == path {
            include_bytes!("../assets/icons/minus.svg")
        } else {
            return Ok(None);
        };
        Ok(Some(Cow::Borrowed(svg)))
    }

    fn list(&self, _: &str) -> Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}
