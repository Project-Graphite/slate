pub mod firewall;
pub mod shelf;
pub mod updates;
pub mod usb;

use crate::registry::Registry;

pub fn register(registry: &mut Registry) {
    updates::register(registry);
    usb::register(registry);
}
