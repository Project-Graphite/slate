use crate::collect::discord::Discord;
use crate::config::Config;
use crate::hub::Hub;
use crate::mods::{Mod, Switched};
use crate::services::{Service, Services};
use serde_json::Value;
use std::collections::HashMap;
use std::io;
use std::sync::Arc;
use std::time::Duration;

pub type Run = Box<dyn FnOnce(Arc<Hub>) + Send>;
type Act = Box<dyn Fn(&Value) -> Result<Value, String> + Send + Sync>;

pub type Apart = Box<dyn FnMut(&[u8]) -> io::Result<()> + Send>;

pub trait Pipe {
    fn send(&mut self, bytes: &[u8]) -> io::Result<()>;
    fn take(&mut self, patience: Duration) -> io::Result<Vec<u8>>;
    fn alive(&self) -> bool;
    fn apart(&self) -> Apart;
}

pub type Stream = Box<dyn Fn(&Value, &mut dyn Pipe) + Send + Sync>;

pub struct Family {
    pub topics: &'static [&'static str],
    pub act: Act,
}

pub struct Registry {
    pub hub: Arc<Hub>,
    pub config: Arc<Config>,
    pub discord: Arc<Discord>,
    pub watched: Vec<(&'static str, Run)>,
    pub always: Vec<(&'static str, Run)>,
    pub families: HashMap<&'static str, Family>,
    pub streams: HashMap<&'static str, Stream>,
    pub services: Services,
    pub mods: Vec<&'static Mod>,
    pub switches: Vec<(&'static str, Switched)>,
}

impl Registry {
    pub fn new(hub: Arc<Hub>, config: Arc<Config>) -> Self {
        Self {
            discord: Arc::new(Discord::new(hub.clone(), config.clone())),
            hub,
            config,
            watched: Vec::new(),
            always: Vec::new(),
            families: HashMap::new(),
            streams: HashMap::new(),
            services: Services::default(),
            mods: Vec::new(),
            switches: Vec::new(),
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

    pub fn stream(
        &mut self,
        name: &'static str,
        run: impl Fn(&Value, &mut dyn Pipe) + Send + Sync + 'static,
    ) {
        self.streams.insert(name, Box::new(run));
    }

    pub fn service(&mut self, service: &'static Service) {
        self.services.add([service]);
    }

    pub fn integration(&mut self, one: &'static Mod) {
        self.mods.push(one);
    }

    pub fn switched(&mut self, id: &'static str, run: impl Fn(bool) + Send + Sync + 'static) {
        self.switches.push((id, Box::new(run)));
    }
}
