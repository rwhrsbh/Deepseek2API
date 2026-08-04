use std::path::PathBuf;
use std::fs;
use parking_lot::RwLock;
use crate::types::AppConfig;

pub struct ConfigStore {
    path: PathBuf,
    inner: RwLock<AppConfig>,
}

impl ConfigStore {
    pub fn new(path: PathBuf) -> Self {
        let config = if path.exists() {
            let data = fs::read_to_string(&path).unwrap_or_default();
            serde_json::from_str(&data).unwrap_or_default()
        } else {
            let cfg = AppConfig::default();
            if let Some(p) = path.parent() {
                let _ = fs::create_dir_all(p);
            }
            let json = serde_json::to_string_pretty(&cfg).unwrap();
            let _ = fs::write(&path, &json);
            cfg
        };
        Self { path, inner: RwLock::new(config) }
    }

    pub fn read(&self) -> AppConfig {
        self.inner.read().clone()
    }

    pub fn write<F>(&self, f: F)
    where F: FnOnce(&mut AppConfig) {
        let mut cfg = self.inner.write();
        f(&mut cfg);
        let json = serde_json::to_string_pretty(&*cfg).unwrap();
        let _ = fs::write(&self.path, &json);
    }

    pub fn account_count(&self) -> usize { self.read().accounts.len() }
    pub fn valid_count(&self) -> usize { self.read().accounts.iter().filter(|a| a.is_valid).count() }
}

use std::sync::Arc;

#[derive(Clone)]
pub struct SharedStore(pub Arc<ConfigStore>);

impl SharedStore {
    pub fn from_path(path: PathBuf) -> Self {
        Self(Arc::new(ConfigStore::new(path)))
    }

    pub fn read(&self) -> AppConfig {
        self.0.read()
    }

    pub fn write<F>(&self, f: F)
    where F: FnOnce(&mut AppConfig) {
        self.0.write(f);
    }

    pub fn account_count(&self) -> usize { self.0.account_count() }
    pub fn valid_count(&self) -> usize { self.0.valid_count() }
}