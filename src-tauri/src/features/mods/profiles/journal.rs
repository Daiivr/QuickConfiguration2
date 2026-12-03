use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
use uuid::Uuid;

use super::{
    Roots,
    files::{atomic_write, checked, is_link, metadata, optional_read, relative, same_or_below},
};

#[derive(Clone, Serialize, Deserialize, Ord, PartialOrd, Eq, PartialEq)]
pub enum Target {
    ModFile(PathBuf, PathBuf),
    Game(PathBuf),
    CustomIni,
    Mods,
    Resources,
    Legacy,
    Catalog,
    PreviousCatalog,
}

impl Target {
    pub fn resolve(&self, roots: &Roots) -> Result<PathBuf> {
        Ok(match self {
            Self::ModFile(folder, file) => {
                let folder = relative(folder)?;
                ensure!(
                    folder.components().count() == 1
                        && !folder.as_os_str().eq_ignore_ascii_case(".mod-profiles")
                        && !folder.as_os_str().eq_ignore_ascii_case("_tmp"),
                    "Invalid mod library folder"
                );
                let file = relative(file)?;
                ensure!(!file.as_os_str().is_empty(), "Invalid mod filename");
                checked(&roots.mods, &folder.join(file), false)?
            }
            Self::Game(rel) => {
                let path = checked(&roots.game, rel, true)?;
                ensure!(
                    path != roots.game
                        && !same_or_below(&path, &roots.mods)
                        && !same_or_below(&path, &roots.ini),
                    "Mod destination overlaps a configuration folder: {}",
                    path.display()
                );
                path
            }
            Self::CustomIni => checked(
                &roots.ini,
                Path::new(&format!("{}Custom.ini", roots.prefix)),
                false,
            )?,
            Self::Mods => checked(&roots.mods, Path::new("mods.json"), false)?,
            Self::Resources => checked(&roots.mods, Path::new("resources.txt"), false)?,
            Self::Legacy => checked(&roots.mods, Path::new("managed.xml"), false)?,
            Self::Catalog => checked(&roots.library()?, Path::new("profiles.json"), false)?,
            Self::PreviousCatalog => checked(
                &roots.library()?,
                Path::new("profiles.previous.json"),
                false,
            )?,
        })
    }
}

#[derive(Serialize, Deserialize)]
enum Preimage {
    Absent,
    File,
    Link(PathBuf),
}

#[derive(Serialize, Deserialize)]
pub struct Journal {
    roots: Roots,
    entries: Vec<(Target, Preimage)>,
}

impl Journal {
    pub fn begin(roots: &Roots, targets: BTreeSet<Target>) -> Result<PathBuf> {
        let library = roots.library()?;
        let pending = checked(&library, Path::new("pending"), false)?;
        ensure!(
            !pending.try_exists()?,
            "An interrupted profile switch needs recovery"
        );
        let id = Uuid::new_v4().to_string();
        let backups = checked(&library, Path::new("backups"), false)?;
        fs::create_dir_all(&backups)?;
        let staging = tempfile::Builder::new()
            .prefix(".preparing-")
            .tempdir_in(&backups)?;
        let dir = staging.path();
        let mut entries = Vec::new();
        for target in targets {
            let path = target.resolve(roots)?;
            let before = match metadata(&path)? {
                None => Preimage::Absent,
                Some(m) if is_link(&m) => {
                    let target = path.canonicalize()?;
                    ensure!(
                        target.is_file() && same_or_below(&target, &roots.mods),
                        "Unrecognized file link at {}",
                        path.display()
                    );
                    Preimage::Link(target.strip_prefix(&roots.mods)?.to_owned())
                }
                Some(m) => {
                    ensure!(m.is_file(), "Expected file at {}", path.display());
                    let backup = dir.join(entries.len().to_string());
                    let mut out = File::create_new(&backup)?;
                    io::copy(&mut File::open(&path)?, &mut out)
                        .with_context(|| format!("Backing up {}", path.display()))?;
                    out.sync_all()?;
                    out.set_permissions(m.permissions())?;
                    Preimage::File
                }
            };
            entries.push((target, before));
        }
        let journal = Self {
            roots: roots.clone(),
            entries,
        };
        atomic_write(
            &dir.join("manifest.json"),
            &serde_json::to_vec_pretty(&journal)?,
        )?;
        let final_dir = backups.join(&id);
        fs::rename(dir, &final_dir)?;
        atomic_write(&pending, id.as_bytes())?;
        Ok(final_dir)
    }

    pub fn finish(roots: &Roots, backup: &Path, latest: &str) -> Result<()> {
        let library = roots.library()?;
        fs::remove_file(library.join("pending"))?;
        if let Err(e) = Self::rotate(&library, backup, latest) {
            log::warn!("Could not rotate completed profile backups: {e:#}");
        }
        Ok(())
    }

    fn rotate(library: &Path, backup: &Path, latest: &str) -> Result<()> {
        let pointer = checked(library, Path::new(latest), false)?;
        let previous = optional_read(&pointer)?;
        let id = backup
            .file_name()
            .and_then(|v| v.to_str())
            .context("Missing backup ID")?;
        atomic_write(&pointer, id.as_bytes())?;
        if let Some(bytes) = previous {
            let old = Uuid::parse_str(std::str::from_utf8(&bytes)?)?.to_string();
            if old == id {
                return Ok(());
            }
            let dir = checked(library, &Path::new("backups").join(old), false)?;
            let manifest = checked(&dir, Path::new("manifest.json"), false)?;
            let journal: Self = serde_json::from_slice(&fs::read(&manifest)?)?;
            for (index, (_, before)) in journal.entries.iter().enumerate() {
                if matches!(before, Preimage::File) {
                    let file = checked(&dir, Path::new(&index.to_string()), false)?;
                    #[cfg(windows)]
                    if fs::metadata(&file)?.permissions().readonly() {
                        crate::utils::fs_util::set_file_readonly(&file, false)?;
                    }
                    fs::remove_file(file)?;
                }
            }
            fs::remove_file(manifest)?;
            fs::remove_dir(dir)?;
        }
        Ok(())
    }

    pub fn recover(roots: &Roots) -> Result<()> {
        Self::rollback(roots, true)
    }

    pub fn rollback(roots: &Roots, restore_ini: bool) -> Result<()> {
        let library = roots.library()?;
        let pending = checked(&library, Path::new("pending"), false)?;
        let Some(id) = optional_read(&pending)? else {
            return Ok(());
        };
        let id = Uuid::parse_str(std::str::from_utf8(&id)?)?.to_string();
        let dir = checked(&library, &Path::new("backups").join(id), false)?;
        let manifest = checked(&dir, Path::new("manifest.json"), false)?;
        let journal: Self = serde_json::from_slice(&fs::read(manifest)?)?;
        ensure!(
            roots == &journal.roots,
            "Backup paths differ from this game configuration. Recovery files: {}",
            dir.display()
        );
        for (i, (target, before)) in journal.entries.iter().enumerate() {
            if !restore_ini && matches!(target, Target::CustomIni) {
                continue;
            }
            let path = target.resolve(roots)?;
            match before {
                Preimage::Absent => {
                    if metadata(&path)?.is_some() {
                        fs::remove_file(&path)?;
                    }
                }
                Preimage::File => {
                    let source = checked(&dir, Path::new(&i.to_string()), false)?;
                    let permissions = fs::metadata(&source)?.permissions();
                    if metadata(&path)?.is_some_and(|m| m.is_file() && !is_link(&m))
                        && crate::utils::fs_util::files_equal(&path, &source)?
                    {
                        if fs::metadata(&path)?.permissions() != permissions {
                            fs::set_permissions(&path, permissions)?;
                        }
                        continue;
                    }
                    let parent = path.parent().context("Missing parent")?;
                    fs::create_dir_all(parent)?;
                    let mut tmp = NamedTempFile::new_in(parent)?;
                    io::copy(&mut File::open(&source)?, &mut tmp)?;
                    tmp.as_file().sync_all()?;
                    #[cfg(windows)]
                    let locked = metadata(&path)?
                        .is_some_and(|m| !is_link(&m) && m.permissions().readonly());
                    #[cfg(windows)]
                    if locked {
                        crate::utils::fs_util::set_file_readonly(&path, false)?;
                    }
                    if let Err(err) = tmp.persist(&path) {
                        #[cfg(windows)]
                        if locked {
                            crate::utils::fs_util::set_file_readonly(&path, true)?;
                        }
                        return Err(err.into());
                    }
                    fs::set_permissions(&path, permissions)?;
                }
                Preimage::Link(rel) => {
                    ensure!(
                        matches!(target, Target::Game(_)),
                        "Unexpected link in backup"
                    );
                    let src = checked(&roots.mods, &relative(rel)?, false)?;
                    fs::create_dir_all(path.parent().context("Missing parent")?)?;
                    if metadata(&path)?.is_some() {
                        fs::remove_file(&path)?;
                    }
                    crate::utils::fs_util::symlink_file(src, path)?;
                }
            }
        }
        fs::remove_file(pending)?;
        Ok(())
    }
}
