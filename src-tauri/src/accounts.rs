
use crate::config::SharedStore;
use crate::types::Account;

pub struct AccountPool {
    store: SharedStore,
    last_idx: parking_lot::Mutex<usize>,
}

impl AccountPool {
    pub fn new(store: SharedStore) -> Self {
        Self { store, last_idx: parking_lot::Mutex::new(0) }
    }

    /// Get account by label.
    pub fn get_by_label(&self, label: &str) -> Option<Account> {
        self.store.read().accounts.iter().find(|a| a.label == label).cloned()
    }

    /// Round-robin next valid account. Returns None if pool empty.
    pub fn next(&self) -> Option<Account> {
        let cfg = self.store.read();
        let valid: Vec<&Account> = cfg.accounts.iter().filter(|a| a.is_valid).collect();
        if valid.is_empty() { return None; }
        let mut idx = self.last_idx.lock();
        let next = *idx % valid.len();
        *idx = (*idx + 1) % valid.len();
        Some(valid[next].clone())
    }

    /// Add account to pool.
    pub fn add(&self, account: Account) {
        self.store.write(|cfg| cfg.accounts.push(account));
    }

    /// Mark account invalid.
    pub fn invalidate(&self, label: &str) {
        self.store.write(|cfg| {
            if let Some(a) = cfg.accounts.iter_mut().find(|a| a.label == label) {
                a.is_valid = false;
            }
        });
    }

    /// Update account: refresh token, session.
    pub fn update(&self, label: &str, token: String, session_id: String) {
        self.store.write(|cfg| {
            if let Some(a) = cfg.accounts.iter_mut().find(|a| a.label == label) {
                a.token = token;
                a.session_id = session_id;
                a.is_valid = true;
            }
        });
    }

    /// Update only the session_id for an account.
    pub fn update_session(&self, label: &str, session_id: String) {
        self.store.write(|cfg| {
            if let Some(a) = cfg.accounts.iter_mut().find(|a| a.label == label) {
                a.session_id = session_id;
                a.is_valid = true;
            }
        });
    }

    pub fn count_valid(&self) -> usize { self.store.valid_count() }
    pub fn count_total(&self) -> usize { self.store.account_count() }
}