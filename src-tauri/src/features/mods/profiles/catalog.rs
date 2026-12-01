use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::Path,
};
use uuid::Uuid;

use super::files::{atomic_write, optional_read};
use crate::features::mods::models::json::ManagedMods;

#[derive(Clone, Debug, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ModProfile {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub selected: BTreeMap<String, String>,
}

#[derive(Debug, Serialize, Deserialize, Type)]
pub struct ModProfileCatalog {
    pub version: u32,
    pub active: Option<String>,
    pub profiles: Vec<ModProfile>,
}

#[derive(Deserialize, Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ModProfileEdit {
    List,
    RestorePrevious,
    Create { name: String },
    Rename { id: String, name: String },
    Duplicate { id: String, name: String },
    Delete { id: String },
    Capture { id: String },
}

impl ModProfileCatalog {
    pub fn load(dir: &Path) -> Result<Self> {
        let path = dir.join("profiles.json");
        let Some(data) = optional_read(&path)? else {
            ensure!(
                !dir.join("profiles.previous.json").try_exists()?,
                "Profile catalog is missing. Restore profiles.previous.json in {}",
                dir.display()
            );
            return Ok(Self {
                version: 1,
                active: None,
                profiles: vec![],
            });
        };
        let catalog: Self = serde_json::from_slice(&data).with_context(|| {
            format!(
                "Invalid {}. Restore a valid profiles.previous.json or transaction backup.",
                path.display()
            )
        })?;
        catalog.validate()?;
        Ok(catalog)
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.version == 1,
            "Unsupported mod profile version {}",
            self.version
        );
        let mut names = HashSet::new();
        let mut ids = HashSet::new();
        for p in &self.profiles {
            ensure!(
                Uuid::parse_str(&p.id).is_ok() && ids.insert(&p.id),
                "Invalid or duplicate profile ID"
            );
            ensure!(
                !p.name.trim().is_empty()
                    && !p.name.contains(char::is_control)
                    && names.insert(p.name.trim().to_lowercase()),
                "Profile names must be unique and nonempty"
            );
            ensure!(
                p.selected.keys().all(|k| !k.trim().is_empty()),
                "Invalid mod identifier"
            );
        }
        ensure!(
            self.active.as_ref().is_none_or(|id| ids.contains(id)),
            "Unknown active profile"
        );
        Ok(())
    }

    pub fn save(&self, dir: &Path) -> Result<()> {
        self.validate()?;
        fs::create_dir_all(dir)?;
        let path = dir.join("profiles.json");
        if let Some(previous) = optional_read(&path)? {
            atomic_write(&dir.join("profiles.previous.json"), &previous)?;
        }
        atomic_write(&path, &serde_json::to_vec_pretty(self)?)
    }

    pub fn get(&self, id: &str) -> Result<&ModProfile> {
        self.profiles
            .iter()
            .find(|p| p.id == id)
            .context("Profile no longer exists")
    }

    pub fn edit(&mut self, change: ModProfileEdit, managed: &ManagedMods) -> Result<()> {
        let selection = || -> BTreeMap<String, String> {
            managed
                .mods
                .iter()
                .filter(|m| m.enabled)
                .map(|m| (m.key.clone(), m.title.clone()))
                .collect()
        };
        match change {
            ModProfileEdit::List | ModProfileEdit::RestorePrevious => (),
            ModProfileEdit::Create { name } => self.profiles.push(ModProfile {
                id: Uuid::new_v4().to_string(),
                name: name.trim().into(),
                enabled: managed.enabled,
                selected: selection(),
            }),
            ModProfileEdit::Duplicate { id, name } => {
                let mut copy = self.get(&id)?.clone();
                copy.id = Uuid::new_v4().to_string();
                copy.name = name.trim().into();
                self.profiles.push(copy);
            }
            ModProfileEdit::Rename { id, name } => {
                self.profiles
                    .iter_mut()
                    .find(|p| p.id == id)
                    .context("Unknown profile")?
                    .name = name.trim().into();
            }
            ModProfileEdit::Delete { id } => {
                self.get(&id)?;
                self.profiles.retain(|p| p.id != id);
                if self.active.as_ref() == Some(&id) {
                    self.active = None;
                }
            }
            ModProfileEdit::Capture { id } => {
                let p = self
                    .profiles
                    .iter_mut()
                    .find(|p| p.id == id)
                    .context("Unknown profile")?;
                p.selected.retain(|key, _| managed.get_mod(key).is_none());
                p.selected.extend(selection());
                p.enabled = managed.enabled;
            }
        }
        self.validate()
    }
}
