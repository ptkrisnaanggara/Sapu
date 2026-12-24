use crate::fsutil::{children, name};
use crate::{Env, Progress, lens};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Account {
    pub provider: &'static str,
    pub account: String,
    pub tree: lens::Node,
}

/// Local footprint of cloud folders. Read-only on purpose: deleting here would delete in the cloud.
pub fn scan(env: &Env, p: &Progress) -> Vec<Account> {
    let mut out = vec![];
    let icloud = env.lib("Mobile Documents/com~apple~CloudDocs");
    if let Some(tree) = lens::scan(&icloud, p) {
        out.push(Account { provider: "iCloud Drive", account: String::new(), tree });
    }
    for dir in children(&env.lib("CloudStorage")) {
        let n = name(&dir);
        let provider = match n.split('-').next().unwrap_or_default() {
            "GoogleDrive" => "Google Drive",
            "OneDrive" => "OneDrive",
            "Dropbox" => "Dropbox",
            "Box" => "Box",
            _ => continue,
        };
        let account = n.split_once('-').map(|x| x.1.to_owned()).unwrap_or_default();
        if let Some(tree) = lens::scan(&dir, p) {
            out.push(Account { provider, account, tree });
        }
    }
    out
}
