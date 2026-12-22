pub mod approvals;
mod hermes;
mod models;
mod sessions;

use crate::registry::Registry;

pub fn register(registry: &mut Registry) {
    sessions::register(registry);
    approvals::register(registry);
    models::register(registry);
    hermes::register(registry);
}
