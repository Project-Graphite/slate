use crate::icons;
use crate::mods::{Mod, WEB};
use crate::registry::Registry;

static PAGES: Mod = Mod::new(
    WEB,
    "pages",
    "Web pages",
    "A web page by its address",
    icons::LINK,
    &[],
    &["webpage"],
);

pub fn register(registry: &mut Registry) {
    registry.integration(&PAGES);
}
