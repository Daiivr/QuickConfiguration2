use super::*;
use crate::features::mods::{deployment::CONFIG_FILE_EXTENSIONS, installation};
use std::collections::BTreeMap;

pub(super) struct Replacement {
    folder: PathBuf,
    destination: PathBuf,
    changes: BTreeMap<PathBuf, Option<PathBuf>>,
}

impl Replacement {
    pub(super) fn add_targets(&self, targets: &mut BTreeSet<Target>) -> Result<()> {
        for file in self.changes.keys() {
            targets.insert(Target::ModFile(self.folder.clone(), file.clone()));
            add_game_file(targets, self.destination.join(file))?;
        }
        Ok(())
    }

    pub(super) fn install(&self, roots: &Roots) -> Result<()> {
        for (file, source) in &self.changes {
            let path = Target::ModFile(self.folder.clone(), file.clone()).resolve(roots)?;
            if path.try_exists()? {
                if let Some(source) = source
                    && crate::utils::fs_util::files_equal(source, &path)?
                {
                    continue;
                }
                fs::remove_file(&path)?;
            }
            if let Some(source) = source {
                fs::create_dir_all(path.parent().context("Missing mod file parent")?)?;
                fs::copy(source, &path)
                    .with_context(|| format!("Installing {}", file.display()))?;
            }
        }
        Ok(())
    }
}

pub fn update_from_file(
    roots: &Roots,
    key: &str,
    file: &Path,
    version: Option<String>,
    settings: &ModManagerSettings,
    bypass_readonly: bool,
) -> Result<Deployment> {
    let mut catalog = edit(roots, catalog::ModProfileEdit::List)?;
    let mut managed = mods::load_mods(&roots.mods)?.context("Missing mod library")?;
    let item = managed.get_mod(key).context("Mod is no longer installed")?;
    let folder = relative(Path::new(&item.folder_name))?;
    ensure!(
        folder.components().count() == 1
            && !folder.as_os_str().eq_ignore_ascii_case("_tmp")
            && !folder.as_os_str().eq_ignore_ascii_case(".mod-profiles"),
        "Invalid mod library folder"
    );
    ensure!(
        managed
            .mods
            .iter()
            .filter(|m| m.folder_name.eq_ignore_ascii_case(&item.folder_name))
            .count()
            == 1,
        "Multiple installed mods share this folder"
    );
    let original = checked(&roots.mods, &folder, false)?;
    let scratch = tempfile::tempdir_in(&roots.mods)?;
    let entries = installation::create_temp_folder_from_file_or_archive(scratch.path(), file)?;
    let paths = installation::uncheck_unneeded_entries(entries);
    ensure!(!paths.is_empty(), "No installable files in this package");
    let package = mods::get_mods_temp_path(scratch.path());
    let detected = installation::detect_root_folder(&package)?;
    let destination = relative(Path::new(&item.options.root_folder))?;
    let mut changes = BTreeMap::new();
    visit_files(&original, Path::new(""), 0, &mut |path| {
        changes.insert(path, None);
        Ok(())
    })?;
    for path in paths {
        let rel = relative(Path::new(&path))?;
        let source = checked(&package, &rel, false)?;
        ensure!(source.is_file(), "Missing file: {}", rel.display());
        let target = if destination.as_os_str().is_empty() {
            relative(Path::new(&detected))?.join(rel)
        } else if let Some(first) = rel.iter().next()
            && destination.as_os_str().eq_ignore_ascii_case("Data")
            && first.eq_ignore_ascii_case("Data")
        {
            rel.components().skip(1).collect()
        } else {
            rel
        };
        changes.insert(target, Some(source));
    }
    if settings.keep_config_files {
        changes.retain(|rel, _| {
            !(rel.extension().is_some_and(|ext| {
                CONFIG_FILE_EXTENSIONS
                    .iter()
                    .any(|v| ext.eq_ignore_ascii_case(v))
            }) && original.join(rel).is_file())
        });
    }
    let replacement = Replacement {
        folder,
        destination,
        changes,
    };
    let item = managed
        .mods
        .iter_mut()
        .find(|m| m.key == key)
        .context("Missing mod")?;
    item.enabled = true;
    if let Some(version) = version {
        item.version = version;
    }
    item.nexus_file_id = None;
    if let Some(id) = &catalog.active {
        let profile = catalog
            .profiles
            .iter_mut()
            .find(|p| &p.id == id)
            .context("Missing active profile")?;
        profile.selected.insert(key.to_owned(), item.title.clone());
        profile.enabled = true;
    }
    managed.enabled = true;
    deploy_transaction(
        roots,
        catalog,
        managed,
        settings,
        bypass_readonly,
        Some(&replacement),
    )
}
