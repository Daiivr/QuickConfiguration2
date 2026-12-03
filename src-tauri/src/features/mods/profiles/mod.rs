pub mod catalog;
pub(super) mod files;
mod ini;
mod journal;
mod process;
mod update;
pub use update::update_from_file;
#[cfg(test)]
mod tests;

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeSet, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

use self::ini::ArchiveSetting;
use crate::features::{
    game::paths::game_installation::validate_game_path,
    mods::{
        self,
        deployment::{DeployModsOptions, deploy_mods},
        models::json::ManagedMods,
    },
    resourcelists::ResourceList,
    stores::{profiles::models::json::Profile, settings::models::ModManagerSettings},
};
use catalog::ModProfileCatalog;
use files::{atomic_write, checked, is_link, optional_read, relative};
use journal::{Journal, Target};

pub static PROFILE_LOCK: Mutex<()> = Mutex::new(());

pub fn lock_library(path: &str) -> Result<std::sync::MutexGuard<'static, ()>> {
    let guard = PROFILE_LOCK
        .try_lock()
        .map_err(|_| anyhow::anyhow!("Another mod operation is running"))?;
    ensure!(
        !Path::new(path).join(".mod-profiles/pending").try_exists()?,
        "Recover the interrupted mod operation first"
    );
    Ok(guard)
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Roots {
    game: PathBuf,
    mods: PathBuf,
    ini: PathBuf,
    prefix: String,
}

impl Roots {
    pub fn new(profile: &Profile) -> Result<Self> {
        ensure!(
            validate_game_path(&profile.installation_path),
            "Invalid Fallout 76 installation"
        );
        let prefix = &profile.ini_prefix;
        ensure!(
            !prefix.is_empty()
                && prefix
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'),
            "Invalid INI prefix"
        );
        let ini = Path::new(&profile.ini_path).canonicalize()?;
        ensure!(
            checked(&ini, Path::new(&format!("{prefix}.ini")), false)?.is_file(),
            "Missing game INI in {}",
            ini.display()
        );
        let mods = Path::new(&profile.mods_path);
        ensure!(mods.is_absolute(), "Choose an absolute mod library path");
        fs::create_dir_all(mods)?;
        let roots = Self {
            game: Path::new(&profile.installation_path).canonicalize()?,
            mods: mods.canonicalize()?,
            ini,
            prefix: prefix.clone(),
        };
        ensure!(
            roots.game != roots.mods && roots.mods != roots.ini,
            "Choose separate game, mod library and INI folders"
        );
        Ok(roots)
    }
    fn library(&self) -> Result<PathBuf> {
        checked(&self.mods, Path::new(".mod-profiles"), false)
    }
}

pub fn recover_if_pending(profile: &Profile) -> Result<bool> {
    if profile.mods_path.is_empty()
        || !Path::new(&profile.mods_path)
            .join(".mod-profiles/pending")
            .try_exists()?
    {
        return Ok(false);
    }
    process::require_stopped(&profile.executable_name)?;
    Journal::recover(&Roots::new(profile)?)?;
    Ok(true)
}

pub fn guard_game(profile: &Profile) -> Result<()> {
    process::require_stopped(&profile.executable_name)
}

pub fn edit(roots: &Roots, change: catalog::ModProfileEdit) -> Result<ModProfileCatalog> {
    let dir = roots.library()?;
    ensure!(
        !dir.join("pending").try_exists()?,
        "Recover the interrupted switch before editing profiles"
    );
    checked(&dir, Path::new("profiles.json"), false)?;
    checked(&dir, Path::new("profiles.previous.json"), false)?;
    if matches!(change, catalog::ModProfileEdit::RestorePrevious) {
        let previous = fs::read(dir.join("profiles.previous.json"))
            .context("No previous catalog backup available")?;
        let mut restored: ModProfileCatalog = serde_json::from_slice(&previous)?;
        restored.validate()?;
        restored.active = None;
        let path = dir.join("profiles.json");
        if let Some(damaged) = optional_read(&path)? {
            atomic_write(
                &dir.join(format!("profiles.saved-{}.json", uuid::Uuid::new_v4())),
                &damaged,
            )?;
        }
        atomic_write(&path, &serde_json::to_vec_pretty(&restored)?)?;
        return Ok(restored);
    }
    let mut catalog = ModProfileCatalog::load(&dir)?;
    if !matches!(change, catalog::ModProfileEdit::List) {
        let managed = mods::load_mods(&roots.mods)?.unwrap_or_default();
        catalog.edit(change, &managed)?;
        catalog.save(&dir)?;
    }
    Ok(catalog)
}

fn add_game_file(targets: &mut BTreeSet<Target>, path: PathBuf) -> Result<()> {
    ensure!(path.file_name().is_some(), "Empty mod file path");
    targets.insert(Target::Game(path.with_added_extension("old")));
    targets.insert(Target::Game(path));
    Ok(())
}

fn inventory(
    source: &Path,
    destination: &Path,
    targets: &mut BTreeSet<Target>,
    depth: u32,
) -> Result<()> {
    visit_files(source, destination, depth, &mut |path| {
        add_game_file(targets, path)
    })
}

fn visit_files(
    source: &Path,
    destination: &Path,
    depth: u32,
    visit: &mut impl FnMut(PathBuf) -> Result<()>,
) -> Result<()> {
    ensure!(depth <= 50, "Mod folder exceeds the deployment depth limit");
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let m = fs::symlink_metadata(entry.path())?;
        ensure!(
            !is_link(&m),
            "Linked source inside mod folder: {}",
            entry.path().display()
        );
        let name = entry.file_name();
        let rel = relative(Path::new(&name))?;
        ensure!(
            rel.as_os_str() == name,
            "Ambiguous mod filename at {}",
            entry.path().display()
        );
        let target = destination.join(rel);
        if m.is_dir() {
            visit_files(&entry.path(), &target, depth + 1, visit)?;
        } else {
            ensure!(m.is_file(), "Unsupported mod file");
            visit(target)?;
        }
    }
    Ok(())
}

fn collect_library_archives(
    roots: &Roots,
    managed: &ManagedMods,
    owned: &mut HashSet<String>,
) -> Result<()> {
    for item in &managed.mods {
        let folder = relative(Path::new(&item.folder_name))?;
        ensure!(
            folder.components().count() == 1
                && !item.folder_name.eq_ignore_ascii_case(".mod-profiles"),
            "Invalid mod folder"
        );
        let source = checked(&roots.mods, &folder, false)?;
        if !source.is_dir() {
            continue;
        }
        let dest = relative(Path::new(&item.options.root_folder))?;
        let mut dirs = vec![];
        if dest.as_os_str().is_empty() {
            for entry in fs::read_dir(&source)? {
                let entry = entry?;
                if entry.file_name().eq_ignore_ascii_case("Data") && entry.file_type()?.is_dir() {
                    dirs.push(checked(&source, Path::new(&entry.file_name()), false)?);
                }
            }
        } else if dest.as_os_str().eq_ignore_ascii_case("Data") {
            dirs.push(source);
        }
        for dir in dirs {
            for entry in fs::read_dir(dir)? {
                let entry = entry?;
                let name = entry.file_name();
                if let Some(name) = name.to_str()
                    && name.to_ascii_lowercase().ends_with(".ba2")
                    && entry.file_type()?.is_file()
                {
                    owned.insert(name.to_lowercase());
                }
            }
        }
    }
    Ok(())
}

pub fn save_resources(
    roots: &Roots,
    key: &str,
    resources: &ResourceList,
    bypass_readonly: bool,
) -> Result<()> {
    let path = Target::CustomIni.resolve(roots)?;
    let before = optional_read(&path)?;
    let original = std::str::from_utf8(before.as_deref().unwrap_or_default())?;
    let output = ArchiveSetting::read(original, key)?.replace(resources)?;
    let targets = BTreeSet::from([Target::CustomIni, Target::Resources]);
    let backup = Journal::begin(roots, targets)?;
    let mut ini_written = false;
    let mut apply = || -> Result<()> {
        ensure!(
            optional_read(&path)? == before,
            "Custom INI changed while saving resources"
        );
        if original != output {
            files::write_ini(&path, output.as_bytes(), bypass_readonly)?;
            ini_written = true;
        }
        atomic_write(
            &Target::Resources.resolve(roots)?,
            resources.serialize("\n").as_bytes(),
        )?;
        Journal::finish(roots, &backup, "latest-resources")
    };
    if let Err(e) = apply() {
        Journal::rollback(roots, ini_written).with_context(|| {
            format!(
                "Resource save failed: {e:#}. Restore from {}",
                backup.display()
            )
        })?;
        return Err(e);
    }
    Ok(())
}

pub fn activate(
    roots: &Roots,
    id: &str,
    settings: &ModManagerSettings,
    bypass_readonly: bool,
) -> Result<(ModProfileCatalog, ManagedMods, ResourceList, ::ini::Ini)> {
    let mut catalog = edit(roots, catalog::ModProfileEdit::List)?;
    let profile = catalog.get(id)?;
    let mut managed = mods::load_mods(&roots.mods)?.unwrap_or_default();
    let missing: Vec<String> = profile
        .selected
        .iter()
        .filter(|(key, _)| managed.get_mod(key).is_none())
        .map(|(key, title)| format!("{title} ({key})"))
        .collect();
    ensure!(
        missing.is_empty(),
        "Missing mods: {}. Reinstall them or choose another profile.",
        missing.join(", ")
    );
    for item in &mut managed.mods {
        item.enabled = profile.selected.contains_key(&item.key);
    }
    managed.enabled = profile.enabled;
    catalog.active = Some(id.to_owned());
    deploy_transaction(roots, catalog, managed, settings, bypass_readonly, None)
}

type Deployment = (ModProfileCatalog, ManagedMods, ResourceList, ::ini::Ini);

fn deploy_transaction(
    roots: &Roots,
    catalog: ModProfileCatalog,
    mut managed: ManagedMods,
    settings: &ModManagerSettings,
    bypass_readonly: bool,
    replacement: Option<&update::Replacement>,
) -> Result<Deployment> {
    let mut targets = BTreeSet::from([
        Target::Mods,
        Target::Resources,
        Target::CustomIni,
        Target::Catalog,
        Target::PreviousCatalog,
    ]);
    if managed.migrated_from_v1.is_some() {
        targets.insert(Target::Legacy);
    }
    let mut seen = HashSet::new();
    let mut missing = Vec::new();
    for m in &managed.mods {
        ensure!(
            !m.key.is_empty() && seen.insert(&m.key),
            "Duplicate or empty mod key"
        );
        if !m.enabled {
            continue;
        }
        let folder = relative(Path::new(&m.folder_name))?;
        ensure!(
            folder.components().count() == 1
                && !m.folder_name.eq_ignore_ascii_case(".mod-profiles"),
            "Invalid mod folder"
        );
        let src = checked(&roots.mods, &folder, false)?;
        if !src.is_dir() {
            missing.push(m.title.clone());
            continue;
        }
        if managed.enabled {
            let dest = relative(Path::new(&m.options.root_folder))?;
            ensure!(
                dest == Path::new(&m.options.root_folder)
                    || (dest.as_os_str().is_empty() && m.options.root_folder == "."),
                "Invalid mod destination"
            );
            inventory(&src, &dest, &mut targets, 0)?;
        }
    }
    ensure!(
        missing.is_empty(),
        "Missing mods: {}. Reinstall them or choose another profile.",
        missing.join(", ")
    );
    if let Some(update) = replacement {
        update.add_targets(&mut targets)?;
    }
    for state in &managed.state {
        let root = relative(Path::new(&state.root_folder))?;
        ensure!(
            root == Path::new(&state.root_folder)
                || (root.as_os_str().is_empty() && state.root_folder == "."),
            "Invalid previous deployment root"
        );
        for file in &state.files {
            add_game_file(&mut targets, root.join(relative(Path::new(file))?))?;
        }
    }
    let custom = Target::CustomIni.resolve(roots)?;
    let before = optional_read(&custom)?;
    let original = std::str::from_utf8(before.as_deref().unwrap_or_default())
        .context("Unsupported INI encoding; original preserved")?;
    let setting = ArchiveSetting::read(original, &settings.resource_list)?;
    let mut resources = setting.resources.clone();
    let mut outgoing: HashSet<String> = targets
        .iter()
        .filter_map(|target| {
            let Target::Game(path) = target else {
                return None;
            };
            if path.parent()?.to_str()?.eq_ignore_ascii_case("Data")
                && path.extension()?.eq_ignore_ascii_case("ba2")
            {
                return Some(path.file_name()?.to_str()?.to_lowercase());
            }
            None
        })
        .collect();
    if replacement.is_none() {
        collect_library_archives(roots, &managed, &mut outgoing)?;
    }
    resources
        .resources
        .retain(|name| !outgoing.contains(&name.to_lowercase()));
    let dir = Journal::begin(roots, targets)?;
    let mut updated_ini = ::ini::Ini::new();
    let mut ini_written = false;
    let mut apply = || -> Result<()> {
        if let Some(update) = replacement {
            update.install(roots)?;
        }
        deploy_mods(
            &mut managed,
            &mut resources,
            &roots.mods,
            &roots.game,
            DeployModsOptions {
                copy_method: settings.copy_method.clone(),
                resource_insertion_position: settings.resource_insertion_position.clone(),
                keep_config_files: settings.keep_config_files,
                compare_files: true,
            },
            &|_| {},
        )?;
        let output = setting.replace(&resources)?;
        updated_ini = ::ini::Ini::load_from_str(output.trim_start_matches('\u{feff}'))?;
        ensure!(
            optional_read(&custom)? == before,
            "Custom INI changed during deployment"
        );
        if output != original {
            files::write_ini(&custom, output.as_bytes(), bypass_readonly)?;
            ini_written = true;
        }
        atomic_write(
            &Target::Mods.resolve(roots)?,
            &serde_json::to_vec_pretty(&managed)?,
        )?;
        atomic_write(
            &Target::Resources.resolve(roots)?,
            resources.serialize("\n").as_bytes(),
        )?;
        if managed.migrated_from_v1.is_some() {
            let xml: mods::models::xml::ManagedMods = managed.clone().into();
            atomic_write(
                &Target::Legacy.resolve(roots)?,
                crate::utils::serde_xml::xml_to_string_pretty(&xml)?.as_bytes(),
            )?;
        }
        if catalog.active.is_some() {
            catalog.save(&roots.library()?)?;
        }
        Journal::finish(
            roots,
            &dir,
            if replacement.is_some() {
                "latest-update"
            } else {
                "latest-switch"
            },
        )
    };
    if let Err(e) = apply() {
        if let Err(restore) = Journal::rollback(roots, ini_written) {
            bail!(
                "Mod deployment failed: {e:#}. Recovery needs attention: {restore:#}. Backup: {}",
                dir.display()
            );
        }
        bail!("Mod deployment failed; previous configuration restored: {e:#}");
    }
    Ok((catalog, managed, resources, updated_ini))
}
