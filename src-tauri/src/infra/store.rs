//! Perfis e preferências em JSON, em ~/.config/app.travessia.vpn/.

use crate::domain::profile::Profile;
use crate::domain::settings::Settings;
use serde::{de::DeserializeOwned, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Lê e grava um arquivo JSON inteiro, de forma atômica (grava ao lado e renomeia).
struct JsonFile {
    path: PathBuf,
}

impl JsonFile {
    fn load<T: DeserializeOwned + Default>(&self) -> T {
        fs::read_to_string(&self.path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    fn save<T: Serialize>(&self, value: &T) -> Result<(), String> {
        write_json(&self.path, value)
    }
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| crate::trf!("não consegui criar {}: {e}", "couldn't create {}: {e}", dir.display()))?;
    }
    let tmp = path.with_extension("json.tmp");
    let data = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    fs::write(&tmp, data).map_err(|e| crate::trf!("não consegui gravar {}: {e}", "couldn't write {}: {e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| e.to_string())
}

pub struct ProfileStore {
    file: JsonFile,
    lock: Mutex<()>,
}

impl ProfileStore {
    pub fn new(dir: &Path) -> Self {
        ProfileStore { file: JsonFile { path: dir.join("profiles.json") }, lock: Mutex::new(()) }
    }

    pub fn list(&self) -> Vec<Profile> {
        self.file.load()
    }

    pub fn get(&self, id: &str) -> Option<Profile> {
        self.list().into_iter().find(|p| p.id == id)
    }

    pub fn upsert(&self, p: Profile) -> Result<Profile, String> {
        let mut p = p.normalized();
        p.validate()?;
        if p.id.is_empty() {
            p.id = uuid::Uuid::new_v4().to_string();
        }
        let _g = self.lock.lock().unwrap();
        let mut list = self.list();
        match list.iter_mut().find(|x| x.id == p.id) {
            Some(slot) => *slot = p.clone(),
            None => list.push(p.clone()),
        }
        self.file.save(&list)?;
        Ok(p)
    }

    pub fn delete(&self, id: &str) -> Result<(), String> {
        let _g = self.lock.lock().unwrap();
        let mut list = self.list();
        list.retain(|p| p.id != id);
        self.file.save(&list)
    }

    /// Exporta os perfis (sem senhas: elas ficam no cofre do sistema).
    pub fn export(&self, path: &Path) -> Result<usize, String> {
        let list = self.list();
        write_json(path, &list)?;
        Ok(list.len())
    }

    /// Importa perfis de um arquivo exportado. Cada um ganha um id novo; os que já existem
    /// (mesmo gateway, porta e nome) ficam de fora.
    pub fn import(&self, path: &Path) -> Result<usize, String> {
        let text = fs::read_to_string(path).map_err(|e| crate::trf!("não consegui ler o arquivo: {e}", "couldn't read the file: {e}"))?;
        let incoming: Vec<Profile> =
            serde_json::from_str(&text).map_err(|_| crate::i18n::tr("O arquivo não é uma exportação de perfis do Travessia.", "The file is not a Travessia profile export.").to_string())?;
        let mut added = 0;
        for p in incoming {
            let p = p.normalized();
            p.validate().map_err(|e| crate::trf!("Perfil \"{}\": {e}", "Profile \"{}\": {e}", p.name))?;
            let exists = self.list().iter().any(|x| x.host == p.host && x.port == p.port && x.name == p.name);
            if !exists {
                self.upsert(Profile { id: String::new(), ..p })?;
                added += 1;
            }
        }
        Ok(added)
    }
}

pub struct SettingsStore {
    file: JsonFile,
}

impl SettingsStore {
    pub fn new(dir: &Path) -> Self {
        SettingsStore { file: JsonFile { path: dir.join("settings.json") } }
    }

    pub fn get(&self) -> Settings {
        self.file.load()
    }

    pub fn save(&self, s: &Settings) -> Result<(), String> {
        self.file.save(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::profile::sample;

    #[test]
    fn crud_and_import_export() {
        let dir = tempfile::tempdir().unwrap();
        let store = ProfileStore::new(dir.path());
        let saved = store.upsert(Profile { id: String::new(), ..sample() }).unwrap();
        assert!(!saved.id.is_empty());
        assert_eq!(store.list().len(), 1);

        let file = dir.path().join("exportado.json");
        assert_eq!(store.export(&file).unwrap(), 1);
        assert_eq!(store.import(&file).unwrap(), 0, "não duplica o que já existe");

        let other = ProfileStore::new(&dir.path().join("outro"));
        assert_eq!(other.import(&file).unwrap(), 1);
        assert_ne!(other.list()[0].id, saved.id, "importado ganha id novo");

        store.delete(&saved.id).unwrap();
        assert!(store.list().is_empty());
    }

    #[test]
    fn settings_default_when_missing() {
        let dir = tempfile::tempdir().unwrap();
        let s = SettingsStore::new(dir.path());
        assert!(s.get().close_to_tray);
        let mut v = s.get();
        v.auto_connect_id = Some("x".into());
        s.save(&v).unwrap();
        assert_eq!(s.get().auto_connect_id.as_deref(), Some("x"));
    }
}
