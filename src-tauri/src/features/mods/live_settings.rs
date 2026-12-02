mod packed;

use super::{
    deployment::CONFIG_FILE_EXTENSIONS,
    load_mods,
    models::json::ModInstallationState,
    profiles::files::{checked, is_link, relative, same_or_below},
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fs::{self, File, OpenOptions},
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
};

#[derive(Serialize, Type)]
pub struct ModSettingsFiles {
    pub deployed: bool,
    pub files: Vec<String>,
}

#[derive(Deserialize, Type)]
pub struct ModSettingsEdit {
    pub original: String,
    pub contents: String,
}

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|v| v.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

fn is_config(path: &Path) -> bool {
    CONFIG_FILE_EXTENSIONS.contains(&extension(path).as_str())
}

fn staged_settings(dir: &Path, root: &Path, files: &mut BTreeSet<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        let meta = fs::symlink_metadata(&path)?;
        if is_link(&meta) {
            continue;
        }
        if meta.is_dir() {
            staged_settings(&path, root, files)?;
        } else if meta.is_file() && extension(&path) == "ba2" {
            let parent = dir.strip_prefix(root)?;
            for (name, _) in packed_settings(&path) {
                files.insert(parent.join(name));
            }
        } else if meta.is_file() && is_config(&path) {
            files.insert(path.strip_prefix(root)?.to_owned());
        }
    }
    Ok(())
}

fn packed_settings(path: &Path) -> Vec<(String, packed::PackedSetting)> {
    packed::settings(path).unwrap_or_else(|error| {
        log::warn!("Could not inspect settings in {}: {error}", path.display());
        Vec::new()
    })
}

fn deployed_settings(
    game: &Path,
    state: &ModInstallationState,
) -> Result<BTreeMap<PathBuf, Option<packed::PackedSetting>>> {
    let root = relative(Path::new(&state.root_folder))?;
    let mut files = BTreeMap::new();
    let mut archive_dirs: HashMap<PathBuf, HashSet<String>> = HashMap::new();
    for name in &state.files {
        let rel = root.join(relative(Path::new(name))?);
        if !is_config(&rel) && extension(&rel) != "ba2" {
            continue;
        }
        if !checked(game, &rel, true)?.is_file() {
            continue;
        }
        if is_config(&rel) {
            files.entry(rel).or_insert(None);
        } else if let (Some(parent), Some(stem)) =
            (rel.parent(), rel.file_stem().and_then(|v| v.to_str()))
        {
            if parent
                .to_str()
                .is_some_and(|s| s.eq_ignore_ascii_case("Data"))
            {
                for (name, entry) in packed_settings(&game.join(&rel)) {
                    files.insert(parent.join(name), Some(entry));
                }
            }
            let stems = archive_dirs.entry(parent.to_owned()).or_default();
            stems.insert(stem.to_ascii_lowercase());
            stems.insert(format!("{}config", stem.to_ascii_lowercase()));
        }
    }
    for (dir, stems) in archive_dirs {
        for entry in fs::read_dir(game.join(&dir))? {
            let entry = entry?;
            let name = dir.join(entry.file_name());
            if is_config(&name)
                && name
                    .file_stem()
                    .and_then(|v| v.to_str())
                    .is_some_and(|s| stems.contains(&s.to_ascii_lowercase()))
                && entry.path().is_file()
            {
                files.entry(name).or_insert(None);
            }
        }
    }
    Ok(files)
}

pub fn list(game: &Path, library: &Path, key: &str) -> Result<ModSettingsFiles> {
    let mods = load_mods(library)?.context("Mod library not found")?;
    let item = mods.get_mod(key).context("Mod is no longer installed")?;
    let state = mods.get_mod_state(key);
    let files = if let Some(state) = state {
        deployed_settings(game, state)?.into_keys().collect()
    } else {
        let dir = checked(library, Path::new(&item.folder_name), false)?;
        let mut files = BTreeSet::new();
        if dir.is_dir() {
            staged_settings(&dir, &dir, &mut files)?;
        }
        files
    };
    Ok(ModSettingsFiles {
        deployed: state.is_some(),
        files: files
            .into_iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect(),
    })
}

const MAX_SIZE: usize = 8 * 1024 * 1024;

fn read_text(file: &mut File) -> Result<String> {
    ensure!(
        file.metadata()?.len() <= MAX_SIZE as u64,
        "Settings file exceeds 8 MiB"
    );
    let mut text = String::new();
    file.take(MAX_SIZE as u64 + 1)
        .read_to_string(&mut text)
        .context("This editor requires UTF-8 text")?;
    ensure!(
        text.len() <= MAX_SIZE && !text.contains('\0'),
        "Unsupported settings file"
    );
    Ok(text)
}

fn write_text(file: &mut File, text: &str) -> Result<()> {
    file.rewind()?;
    file.write_all(text.as_bytes())?;
    file.set_len(text.len() as u64)?;
    file.sync_all()?;
    Ok(())
}

pub fn edit(
    game: &Path,
    library: &Path,
    key: &str,
    name: &str,
    update: Option<ModSettingsEdit>,
) -> Result<String> {
    let mods = load_mods(library)?.context("Mod library not found")?;
    let state = mods
        .get_mod_state(key)
        .context("Deploy the mod before editing live settings")?;
    let rel = relative(Path::new(name))?;
    let packed = deployed_settings(game, state)?
        .remove(&rel)
        .context("Settings file is no longer deployed")?;
    let live = checked(game, &rel, true)?;
    if update.is_none()
        && !live.try_exists()?
        && let Some(entry) = packed
    {
        entry.create_loose(&live)?;
    }
    let path = live.canonicalize()?;
    let item = mods.get_mod(key).context("Mod is no longer installed")?;
    let source = checked(library, Path::new(&item.folder_name), false)?;
    ensure!(
        same_or_below(&path, &game.canonicalize()?)
            || source
                .canonicalize()
                .is_ok_and(|root| same_or_below(&path, &root)),
        "Settings file points outside the mod and game folders"
    );
    let mut options = OpenOptions::new();
    options.read(true).write(update.is_some());
    #[cfg(windows)]
    if update.is_some() {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(0);
    }
    let mut file = options
        .open(&path)
        .with_context(|| format!("Opening {}", path.display()))?;
    let current = read_text(&mut file)?;
    let Some(update) = update else {
        return Ok(current);
    };
    ensure!(
        current == update.original,
        "File changed on disk. Reopen it before saving."
    );
    let next = update.contents;
    ensure!(
        next.len() <= MAX_SIZE && !next.contains('\0'),
        "Unsupported settings file"
    );
    if extension(&rel) == "json"
        && serde_json::from_str::<serde_json::Value>(current.trim_start_matches('\u{feff}')).is_ok()
    {
        serde_json::from_str::<serde_json::Value>(next.trim_start_matches('\u{feff}'))
            .context("Invalid JSON")?;
    }
    if next != current
        && let Err(e) = write_text(&mut file, &next)
    {
        write_text(&mut file, &current)
            .context("Saving failed and the original could not be restored")?;
        bail!("Could not save settings: {e}");
    }
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::mods::{
        models::json::{ManagedMod, ManagedMods},
        save_mods,
    };

    #[test]
    fn zip_install_keeps_loose_settings_and_recovers_packed_defaults_on_demand() -> Result<()> {
        use crate::features::{
            mods::{
                deployment::{DeployModsOptions, deploy_mods},
                get_mods_temp_path,
                installation::{
                    create_temp_folder_from_file_or_archive, detect_root_folder,
                    uncheck_unneeded_entries,
                },
            },
            resourcelists::ResourceList,
            stores::settings::models::{ModCopyMethod, ResourceInsertionPosition},
        };
        let temp = tempfile::tempdir()?;
        let game = temp.path().join("game");
        let library = game.join("Mods");
        let zip = temp.path().join("package.ZIP");
        fs::copy("tests/fixtures/wrapped-mod-settings.zip", &zip)?;
        let paths =
            uncheck_unneeded_entries(create_temp_folder_from_file_or_archive(&library, &zip)?);
        assert_eq!(paths.len(), 2);
        let root_folder = detect_root_folder(get_mods_temp_path(&library))?;
        assert_eq!(root_folder, ".");
        let mut mods = ManagedMods::default();
        let item = ManagedMod {
            key: "hud".into(),
            folder_name: "HUD".into(),
            enabled: true,
            options: crate::features::mods::models::json::ModInstallationOptions { root_folder },
            ..Default::default()
        };
        mods.install_from_temp_folder(&library, item, paths)?;
        save_mods(&library, &mods)?;
        assert_eq!(list(&game, &library, "hud")?.files.len(), 2);
        let mut resources = ResourceList::default();
        deploy_mods(
            &mut mods,
            &mut resources,
            &library,
            &game,
            DeployModsOptions {
                copy_method: ModCopyMethod::Copy,
                resource_insertion_position: ResourceInsertionPosition::Append,
                keep_config_files: true,
                compare_files: true,
            },
            &|_| {},
        )?;
        save_mods(&library, &mods)?;
        assert_eq!(resources.resources, ["Renamed.ba2"]);
        let found = list(&game, &library, "hud")?;
        assert!(found.deployed);
        assert_eq!(found.files.len(), 2);
        assert_eq!(
            edit(&game, &library, "hud", "Data/Options.json", None)?,
            r#"{"x":1}"#
        );
        let path = game.join("Data/Legacy.json");
        assert!(!path.exists());
        let orig = edit(&game, &library, "hud", "Data/Legacy.json", None)?;
        assert_eq!(orig, r#"{"x":2}"#);
        assert_eq!(fs::read_to_string(&path)?, orig);
        edit(
            &game,
            &library,
            "hud",
            "Data/Legacy.json",
            Some(ModSettingsEdit {
                original: orig,
                contents: r#"{"x":3}"#.into(),
            }),
        )?;
        assert_eq!(
            edit(&game, &library, "hud", "Data/Legacy.json", None)?,
            r#"{"x":3}"#
        );
        assert!(!game.join("outside.json").exists());
        Ok(())
    }

    #[test]
    fn fresh_install_keeps_live_changes_across_redeployment() -> Result<()> {
        use crate::features::{
            mods::{
                deployment::{DeployModsOptions, deploy_mods},
                get_mods_temp_path,
            },
            resourcelists::ResourceList,
            stores::settings::models::{ModCopyMethod, ResourceInsertionPosition},
        };
        let temp = tempfile::tempdir()?;
        let game = temp.path().join("game");
        let library = game.join("Mods");
        let tmp = get_mods_temp_path(&library);
        fs::create_dir_all(&tmp)?;
        fs::write(tmp.join("Example.ba2"), b"test archive")?;
        fs::write(tmp.join("Display.json"), "{\"x\":1}")?;
        let item = ManagedMod {
            key: "example".into(),
            folder_name: "Example".into(),
            enabled: true,
            options: crate::features::mods::models::json::ModInstallationOptions {
                root_folder: "Data".into(),
            },
            ..Default::default()
        };
        let mut mods = ManagedMods::default();
        mods.install_from_temp_folder(&library, item, vec!["Example.ba2", "Display.json"])?;
        save_mods(&library, &mods)?;
        assert_eq!(list(&game, &library, "example")?.files, ["Display.json"]);
        let mut resources = ResourceList::default();
        let options = DeployModsOptions {
            copy_method: ModCopyMethod::Copy,
            resource_insertion_position: ResourceInsertionPosition::Append,
            keep_config_files: true,
            compare_files: true,
        };
        let mut deploy = |mods: &mut ManagedMods| -> Result<()> {
            deploy_mods(
                mods,
                &mut resources,
                &library,
                &game,
                options.clone(),
                &|_| {},
            )?;
            save_mods(&library, mods)
        };
        deploy(&mut mods)?;
        let found = list(&game, &library, "example")?;
        assert!(found.deployed);
        assert_eq!(found.files.len(), 1);
        let original = edit(&game, &library, "example", &found.files[0], None)?;
        let contents = "{\"x\":42}".to_string();
        edit(
            &game,
            &library,
            "example",
            &found.files[0],
            Some(ModSettingsEdit {
                original,
                contents: contents.clone(),
            }),
        )?;
        mods.mods[0].enabled = false;
        deploy(&mut mods)?;
        mods.mods[0].enabled = true;
        deploy(&mut mods)?;
        assert_eq!(
            fs::read_to_string(game.join("Data/Display.json"))?,
            contents
        );
        Ok(())
    }

    #[test]
    fn installed_and_imported_settings_edit_the_live_file_and_preserve_its_links() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let game = temp.path().join("Fallout76");
        let data = game.join("Data");
        let library = game.join("Mods");
        let stage = library.join("HUDChallenges");
        fs::create_dir_all(&data)?;
        fs::create_dir_all(&stage)?;
        fs::write(stage.join("HUDChallenges.json"), "{}")?;
        let mut mods = ManagedMods::default();
        let item = ManagedMod {
            key: "hud".into(),
            folder_name: "HUDChallenges".into(),
            ..Default::default()
        };
        mods.mods.push(item);
        save_mods(&library, &mods)?;
        let pending = list(&game, &library, "hud")?;
        assert!(!pending.deployed);
        assert_eq!(pending.files, ["HUDChallenges.json"]);
        fs::write(data.join("HUDChallenges.ba2"), b"archive")?;
        let original = "{\"x\":1410}";
        let live = data.join("HUDChallenges.json");
        fs::write(&live, original)?;
        let other_view = temp.path().join("mounted.json");
        fs::hard_link(&live, &other_view)?;
        fs::write(data.join("Other.json"), "{}")?;
        fs::create_dir_all(data.join("settings"))?;
        fs::write(data.join("settings/hud.ini"), "a=1")?;
        mods.state.push(ModInstallationState {
            key: "hud".into(),
            root_folder: "Data".into(),
            files: vec!["HUDChallenges.ba2".into(), "settings/hud.ini".into()],
            outdated: false,
        });
        save_mods(&library, &mods)?;
        let found = list(&game, &library, "hud")?;
        assert!(found.deployed);
        let name = Path::new("Data").join("HUDChallenges.json");
        let name = name.to_str().context("test path")?;
        assert_eq!(found.files.len(), 2);
        assert!(found.files.iter().any(|v| v == name));
        assert_eq!(edit(&game, &library, "hud", name, None)?, original);
        let save = |from: &str, to: &str| {
            edit(
                &game,
                &library,
                "hud",
                name,
                Some(ModSettingsEdit {
                    original: from.into(),
                    contents: to.into(),
                }),
            )
        };
        assert!(save(original, "{broken").is_err());
        assert_eq!(fs::read_to_string(&live)?, original);
        let change = "{\"x\":1200}";
        save(original, change)?;
        assert_eq!(fs::read_to_string(&other_view)?, change);
        assert_eq!(fs::read_to_string(stage.join("HUDChallenges.json"))?, "{}");
        assert!(save(original, "{}").is_err());
        assert_eq!(fs::read_to_string(&live)?, change);
        assert!(edit(&game, &library, "hud", "Data/Other.json", None).is_err());
        assert!(edit(&game, &library, "hud", "../Other.json", None).is_err());
        mods.state.clear();
        save_mods(&library, &mods)?;
        assert!(save(change, original).is_err());
        Ok(())
    }
}
