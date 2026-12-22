use crate::config::Config;
use crate::features::Feature;
use crate::hub::Hub;
use crate::services::{Service, Services};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;

type Run = Box<dyn FnOnce(Arc<Hub>) + Send>;
type Act = Box<dyn Fn(&Value) -> Result<Value, String> + Send + Sync>;

pub struct Family {
    pub topics: &'static [&'static str],
    pub act: Act,
}

pub struct Registry {
    pub hub: Arc<Hub>,
    pub config: Arc<Config>,
    pub watched: Vec<(&'static str, Run)>,
    pub always: Vec<(&'static str, Run)>,
    pub families: HashMap<&'static str, Family>,
    pub services: Services,
    pub features: Vec<&'static Feature>,
}

impl Registry {
    pub fn new(hub: Arc<Hub>, config: Arc<Config>) -> Self {
        Self {
            hub,
            config,
            watched: Vec::new(),
            always: Vec::new(),
            families: HashMap::new(),
            services: Services::default(),
            features: Vec::new(),
        }
    }

    pub fn topic(&mut self, topic: &'static str, run: impl FnOnce(Arc<Hub>) + Send + 'static) {
        self.hub.know(topic);
        self.watched.push((topic, Box::new(run)));
    }

    pub fn always(&mut self, name: &'static str, run: impl FnOnce(Arc<Hub>) + Send + 'static) {
        self.always.push((name, Box::new(run)));
    }

    pub fn family(
        &mut self,
        name: &'static str,
        topics: &'static [&'static str],
        act: impl Fn(&Value) -> Result<Value, String> + Send + Sync + 'static,
    ) {
        self.families.insert(
            name,
            Family {
                topics,
                act: Box::new(act),
            },
        );
    }

    pub fn service(&mut self, service: &'static Service) {
        self.services.all.push(service);
    }

    pub fn feature(&mut self, feature: &'static Feature) {
        self.features.push(feature);
    }
}
