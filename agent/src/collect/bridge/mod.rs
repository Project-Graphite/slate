pub mod codes;
pub mod firewall;
pub mod notices;
pub mod tablet;
pub mod updates;
pub mod usb;

use crate::registry::Registry;

pub fn register(registry: &mut Registry) {
    notices::register(registry);
    tablet::register(registry);
    updates::register(registry);
    usb::register(registry);
}
