//! Multi-slot atomic JSON save persistence compatible with Gizlet OS `GIZLET_SAVE_DIR`.

use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct SaveStore {
    root: PathBuf,
}

impl SaveStore {
    pub fn new(save_dir: impl AsRef<Path>) -> Self {
        let root = save_dir.as_ref().join("saves");
        let _ = fs::create_dir_all(&root);
        Self { root }
    }

    fn slot_path(&self, slot: &str) -> Result<PathBuf, String> {
        let clean: String = slot
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .collect();
        if clean.is_empty() || clean.len() > 48 {
            return Err(format!("invalid save slot name {slot:?}"));
        }
        Ok(self.root.join(format!("slot_{clean}.json")))
    }

    pub fn exists(&self, slot: &str) -> bool {
        self.slot_path(slot).map(|p| p.is_file()).unwrap_or(false)
    }

    pub fn write_json(&self, slot: &str, json: &str) -> Result<(), String> {
        let path = self.slot_path(slot)?;
        fs::create_dir_all(&self.root).map_err(|e| format!("create save dir: {e}"))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json.as_bytes()).map_err(|e| format!("write save tmp: {e}"))?;
        fs::rename(&tmp, &path).map_err(|e| format!("commit save file: {e}"))?;
        Ok(())
    }

    pub fn read_json(&self, slot: &str) -> Result<String, String> {
        let path = self.slot_path(slot)?;
        fs::read_to_string(&path).map_err(|e| format!("read save {}: {e}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_and_loads_json_slots_atomically() {
        let dir = std::env::temp_dir().join("gizbox_save_store_test");
        let _ = fs::remove_dir_all(&dir);
        let store = SaveStore::new(&dir);
        assert!(!store.exists("slot1"));
        store.write_json("slot1", r#"{"coins":42,"wood":9}"#).unwrap();
        assert!(store.exists("slot1"));
        assert_eq!(store.read_json("slot1").unwrap(), r#"{"coins":42,"wood":9}"#);
        let _ = fs::remove_dir_all(&dir);
    }
}
