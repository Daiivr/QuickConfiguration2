use super::catalog::ModProfileEdit::*;
use super::journal::{Journal, Target};
use super::*;
use crate::features::mods::models::json::ManagedMod;
use tempfile::{TempDir, tempdir};

const KEY: &str = "sResourceArchive2List";
const INI: &str = "\u{feff}; user's comment\r\n[Archive]\r\n  sResourceArchive2List = manual.ba2  ; retained\r\n[Other]\r\nvolume = 8\r\n";

struct Fixture {
    _temp: TempDir,
    roots: Roots,
    a: String,
    b: String,
    c: String,
}

fn fixture() -> Result<Fixture> {
    let temp = tempdir()?;
    let base = temp.path().canonicalize()?;
    let roots = Roots {
        game: base.join("game"),
        ini: base.join("ini"),
        mods: base.join("game/Mods"),
        prefix: "Fallout76".into(),
    };
    for p in [&roots.game.join("Data"), &roots.ini, &roots.mods] {
        fs::create_dir_all(p)?;
    }
    fs::write(roots.game.join("Data/SeventySix.esm"), "base")?;
    fs::write(roots.ini.join("Fallout76.ini"), b"; original main ini")?;
    fs::write(roots.ini.join("Fallout76Prefs.ini"), b"; original prefs")?;
    fs::write(roots.ini.join("Fallout76Custom.ini"), INI)?;
    let mut managed = ManagedMods::default();
    for key in ["first", "second", "third"] {
        let data = roots.mods.join(key).join("Data");
        fs::create_dir_all(&data)?;
        fs::write(data.join(format!("{key}.ba2")), key)?;
        fs::write(data.join("shared.txt"), key)?;
        managed.mods.push(ManagedMod {
            key: key.into(),
            title: key.into(),
            folder_name: key.into(),
            enabled: false,
            notes: "personal note".into(),
            ..Default::default()
        });
    }
    let mut ids = vec![];
    for i in 0..3 {
        for (j, m) in managed.mods.iter_mut().enumerate() {
            m.enabled = i == j;
        }
        mods::save_mods(&roots.mods, &managed)?;
        let catalog = edit(
            &roots,
            Create {
                name: format!("Set {i}"),
            },
        )?;
        ids.push(
            catalog
                .profiles
                .last()
                .context("Missing profile")?
                .id
                .clone(),
        );
    }
    let [a, b, c]: [String; 3] = ids
        .try_into()
        .map_err(|_| anyhow::anyhow!("Missing profiles"))?;
    Ok(Fixture {
        _temp: temp,
        roots,
        a,
        b,
        c,
    })
}

#[test]
fn repeated_switches_replace_loose_files_and_archives_and_survive_restart() -> Result<()> {
    let f = fixture()?;
    fs::write(f.roots.game.join("Data/shared.txt"), "original")?;
    for (id, key) in [
        (&f.a, "first"),
        (&f.b, "second"),
        (&f.c, "third"),
        (&f.a, "first"),
        (&f.c, "third"),
    ] {
        let (_, managed, resources, _) = activate(&f.roots, id, &Default::default(), false)?;
        assert_eq!(managed.state.len(), 1);
        assert_eq!(managed.state[0].key, key);
        for m in &managed.mods {
            assert_eq!(m.enabled, m.key == key);
            assert_eq!(m.notes, "personal note");
            assert_eq!(
                f.roots.game.join(format!("Data/{}.ba2", m.key)).exists(),
                m.enabled
            );
        }
        assert_eq!(
            fs::read_to_string(f.roots.game.join("Data/shared.txt"))?,
            key
        );
        assert!(resources.resources.contains(&"manual.ba2".into()));
        assert_eq!(resources.resources.len(), 2);
        let current = fs::read_to_string(f.roots.ini.join("Fallout76Custom.ini"))?;
        assert_eq!(
            current,
            INI.replace("manual.ba2", &resources.serialize(","))
        );
        let catalog = ModProfileCatalog::load(&f.roots.library()?)?;
        assert_eq!(catalog.active.as_ref(), Some(id));
    }
    assert_eq!(
        fs::read_to_string(f.roots.ini.join("Fallout76Prefs.ini"))?,
        "; original prefs"
    );
    assert_eq!(
        fs::read_to_string(f.roots.ini.join("Fallout76.ini"))?,
        "; original main ini"
    );
    Ok(())
}

#[test]
fn catalog_operations_are_independent_and_validated() -> Result<()> {
    let f = fixture()?;
    let copy = edit(
        &f.roots,
        Duplicate {
            id: f.a.clone(),
            name: "Copy".into(),
        },
    )?;
    let id = copy
        .profiles
        .last()
        .context("Missing duplicate")?
        .id
        .clone();
    edit(
        &f.roots,
        Rename {
            id: id.clone(),
            name: "Vanilla".into(),
        },
    )?;
    edit(&f.roots, Capture { id: id.clone() })?;
    let loaded = edit(&f.roots, List)?;
    assert!(loaded.get(&id)?.selected.contains_key("third"));
    assert!(loaded.get(&f.a)?.selected.contains_key("first"));
    assert!(
        edit(
            &f.roots,
            Rename {
                id: id.clone(),
                name: " set 0 ".into()
            }
        )
        .is_err()
    );
    activate(&f.roots, &id, &Default::default(), false)?;
    let removed = edit(&f.roots, Delete { id })?;
    assert!(removed.active.is_none());
    assert_eq!(removed.profiles.len(), 3);
    assert!(f.roots.game.join("Data/third.ba2").exists());
    let path = f.roots.library()?.join("profiles.json");
    fs::write(&path, "{broken")?;
    assert!(edit(&f.roots, List).is_err());
    assert_eq!(fs::read_to_string(path)?, "{broken");
    assert_eq!(edit(&f.roots, RestorePrevious)?.profiles.len(), 4);
    Ok(())
}

#[test]
fn missing_mods_and_invalid_paths_fail_before_deployment() -> Result<()> {
    let f = fixture()?;
    activate(&f.roots, &f.a, &Default::default(), false)?;
    let mut managed = mods::load_mods(&f.roots.mods)?.context("Missing mods")?;
    managed.mods.retain(|m| m.key != "second");
    mods::save_mods(&f.roots.mods, &managed)?;
    assert!(activate(&f.roots, &f.b, &Default::default(), false).is_err());
    assert!(
        edit(&f.roots, List)?
            .get(&f.b)?
            .selected
            .contains_key("second")
    );
    fs::rename(f.roots.mods.join("third"), f.roots.mods.join("moved"))?;
    assert!(activate(&f.roots, &f.c, &Default::default(), false).is_err());
    managed.state[0].files.push("../escape".into());
    mods::save_mods(&f.roots.mods, &managed)?;
    assert!(activate(&f.roots, &f.a, &Default::default(), false).is_err());
    assert!(f.roots.game.join("Data/first.ba2").exists());
    assert_eq!(edit(&f.roots, List)?.active, Some(f.a));
    Ok(())
}

#[test]
fn ini_missing_or_malformed_and_duplicate_settings() -> Result<()> {
    let f = fixture()?;
    let custom = f.roots.ini.join("Fallout76Custom.ini");
    for broken in [
        "[Broken\n",
        "[Archive]\nsResourceArchive2List=A\nSRESOURCEARCHIVE2LIST=B\n",
    ] {
        fs::write(&custom, broken)?;
        assert!(activate(&f.roots, &f.a, &Default::default(), false).is_err());
        assert_eq!(fs::read_to_string(&custom)?, broken);
        assert!(!f.roots.game.join("Data/first.ba2").exists());
    }
    fs::remove_file(&custom)?;
    activate(&f.roots, &f.b, &Default::default(), false)?;
    assert!(fs::read_to_string(custom)?.contains("sResourceArchive2List=second.ba2"));
    let empty = ArchiveSetting::read("[Archive]\nsResourceArchive2List=  ; kept\n", KEY)?;
    assert_eq!(
        empty.replace(&ResourceList::parse("x.ba2"))?,
        "[Archive]\nsResourceArchive2List=x.ba2  ; kept\n"
    );
    Ok(())
}

#[test]
fn local_update_replaces_files_reactivates_and_preserves_profile_identity() -> Result<()> {
    let f = fixture()?;
    activate(&f.roots, &f.a, &Default::default(), false)?;
    let folder = f.roots.mods.join("second/Data");
    fs::write(folder.join("options.json"), "my settings")?;
    let package = f._temp.path().join("replacement.ba2");
    fs::write(&package, "new archive")?;
    let settings = ModManagerSettings {
        keep_config_files: true,
        ..Default::default()
    };
    let (catalog, managed, resources, _) = update_from_file(
        &f.roots,
        "second",
        &package,
        Some("2.0".into()),
        &settings,
        false,
    )?;
    assert_eq!(
        managed
            .mods
            .iter()
            .map(|m| m.key.as_str())
            .collect::<Vec<_>>(),
        ["first", "second", "third"]
    );
    let updated = &managed.mods[1];
    assert!(updated.enabled);
    assert_eq!(updated.notes, "personal note");
    assert_eq!(updated.version, "2.0");
    assert_eq!(catalog.get(&f.a)?.selected.len(), 2);
    assert_eq!(catalog.get(&f.b)?.selected.len(), 1);
    assert!(!catalog.get(&f.c)?.selected.contains_key("second"));
    assert!(resources.resources.contains(&"replacement.ba2".into()));
    assert!(!folder.join("second.ba2").exists());
    assert_eq!(
        fs::read_to_string(f.roots.game.join("Data/options.json"))?,
        "my settings"
    );
    assert_eq!(
        fs::read_to_string(f.roots.game.join("Data/replacement.ba2"))?,
        "new archive"
    );
    fs::write(&package, "next archive")?;
    update_from_file(&f.roots, "second", &package, None, &settings, false)?;
    assert_eq!(
        fs::read_to_string(f.roots.game.join("Data/replacement.ba2"))?,
        "next archive"
    );
    activate(&f.roots, &f.c, &settings, false)?;
    activate(&f.roots, &f.b, &settings, false)?;
    assert_eq!(
        fs::read_to_string(f.roots.game.join("Data/replacement.ba2"))?,
        "next archive"
    );
    Ok(())
}

#[test]
fn wrapped_zip_update_preserves_live_settings_without_a_named_profile() -> Result<()> {
    let f = fixture()?;
    let (_, mut mods, _, _) = activate(&f.roots, &f.a, &Default::default(), false)?;
    edit(&f.roots, Delete { id: f.a.clone() })?;
    let item = &mut mods.mods[0];
    item.options.root_folder = "Data".into();
    let folder = f.roots.mods.join("first");
    fs::rename(folder.join("Data/first.ba2"), folder.join("first.ba2"))?;
    fs::write(folder.join("Options.json"), "library settings")?;
    mods::save_mods(&f.roots.mods, &mods)?;
    let data = f.roots.game.join("Data");
    fs::write(data.join("Options.json"), "custom live settings")?;
    let settings = ModManagerSettings {
        keep_config_files: true,
        ..Default::default()
    };
    let (catalog, _, list, _) = update_from_file(
        &f.roots,
        "first",
        Path::new("tests/fixtures/wrapped-mod-settings.zip"),
        None,
        &settings,
        false,
    )?;
    assert!(catalog.active.is_none());
    assert!(list.resources.contains(&"Renamed.ba2".into()));
    assert!(!list.resources.contains(&"first.ba2".into()));
    assert!(!data.join("first.ba2").exists());
    assert!(data.join("Renamed.ba2").is_file());
    assert!(!folder.join("Data/Renamed.ba2").exists());
    assert_eq!(
        fs::read_to_string(data.join("Options.json"))?,
        "custom live settings"
    );
    assert_eq!(
        fs::read_to_string(folder.join("Options.json"))?,
        "library settings"
    );
    Ok(())
}

#[test]
fn failed_local_update_restores_library_deployment_and_profiles() -> Result<()> {
    let f = fixture()?;
    activate(&f.roots, &f.a, &Default::default(), false)?;
    let ini = f.roots.ini.join("Fallout76Custom.ini");
    let metadata = f.roots.mods.join("mods.json");
    let catalog = f.roots.library()?.join("profiles.json");
    let before = [fs::read(&ini)?, fs::read(&metadata)?, fs::read(&catalog)?];
    let invalid = f._temp.path().join("bad,archive.ba2");
    fs::write(&invalid, "bad archive name")?;
    assert!(
        update_from_file(
            &f.roots,
            "first",
            &invalid,
            None,
            &Default::default(),
            false
        )
        .is_err()
    );
    assert_eq!(
        [fs::read(ini)?, fs::read(metadata)?, fs::read(catalog)?],
        before
    );
    for dir in [f.roots.mods.join("first/Data"), f.roots.game.join("Data")] {
        assert_eq!(fs::read_to_string(dir.join("first.ba2"))?, "first");
        assert!(!dir.join("bad,archive.ba2").exists());
    }
    Ok(())
}

#[test]
fn failed_deployment_restores_bytes_metadata_and_active_marker() -> Result<()> {
    let f = fixture()?;
    activate(&f.roots, &f.a, &Default::default(), false)?;
    let custom = f.roots.ini.join("Fallout76Custom.ini");
    let before = fs::read(&custom)?;
    let metadata = fs::read(f.roots.mods.join("mods.json"))?;
    fs::write(f.roots.mods.join("second/Data/oops,comma.ba2"), "bad")?;
    assert!(activate(&f.roots, &f.b, &Default::default(), false).is_err());
    assert_eq!(fs::read(&custom)?, before);
    assert_eq!(fs::read(f.roots.mods.join("mods.json"))?, metadata);
    assert!(f.roots.game.join("Data/first.ba2").exists());
    assert!(!f.roots.game.join("Data/second.ba2").exists());
    assert_eq!(
        fs::read_to_string(f.roots.game.join("Data/shared.txt"))?,
        "first"
    );
    assert_eq!(edit(&f.roots, List)?.active, Some(f.a));
    Ok(())
}

#[test]
fn manual_resource_changes_and_readonly_failure_restore_original() -> Result<()> {
    let f = fixture()?;
    let custom = f.roots.ini.join("Fallout76Custom.ini");
    let text = f.roots.mods.join("resources.txt");
    fs::write(&text, "old")?;
    crate::utils::fs_util::set_file_readonly(&custom, true)?;
    crate::utils::fs_util::set_file_readonly(&text, true)?;
    let resources = ResourceList::parse("manual.ba2,another.ba2");
    assert!(save_resources(&f.roots, KEY, &resources, true).is_err());
    assert_eq!(fs::read_to_string(&custom)?, INI);
    assert!(fs::metadata(&custom)?.permissions().readonly());
    crate::utils::fs_util::set_file_readonly(&text, false)?;
    save_resources(&f.roots, KEY, &resources, true)?;
    assert_eq!(
        fs::read_to_string(&custom)?,
        INI.replace("manual.ba2", "manual.ba2,another.ba2")
    );
    assert_eq!(fs::read_to_string(text)?, "manual.ba2\nanother.ba2");
    Ok(())
}

#[test]
fn removes_manually_listed_disabled_mod_and_preserves_unmanaged_archives() -> Result<()> {
    let f = fixture()?;
    let custom = f.roots.ini.join("Fallout76Custom.ini");
    fs::write(&custom, INI.replace("manual.ba2", "manual.ba2,SECOND.BA2"))?;
    let (_, _, list, _) = activate(&f.roots, &f.a, &Default::default(), false)?;
    assert_eq!(list.resources, ["manual.ba2", "first.ba2"]);
    let mut managed = mods::load_mods(&f.roots.mods)?.context("Missing mods")?;
    managed.enabled = false;
    mods::save_mods(&f.roots.mods, &managed)?;
    edit(&f.roots, Capture { id: f.b.clone() })?;
    let (_, managed, list, _) = activate(&f.roots, &f.b, &Default::default(), false)?;
    assert!(managed.state.is_empty());
    assert!(!managed.enabled);
    assert_eq!(list.resources, ["manual.ba2"]);
    assert_eq!(fs::read_dir(f.roots.library()?.join("backups"))?.count(), 1);
    Ok(())
}

#[cfg(windows)]
#[test]
fn refuses_a_running_configured_executable() -> Result<()> {
    let executable = std::env::current_exe()?;
    let name = executable
        .file_name()
        .and_then(|n| n.to_str())
        .context("Missing test executable name")?;
    let error =
        process::require_stopped(name).expect_err("The running test process must be detected");
    assert!(error.to_string().contains("Close Fallout 76"), "{error:#}");
    Ok(())
}

#[test]
fn unfinished_journal_can_be_recovered_after_restart() -> Result<()> {
    let f = fixture()?;
    let absent = PathBuf::from("Data/new.ba2");
    Journal::begin(
        &f.roots,
        BTreeSet::from([Target::CustomIni, Target::Game(absent.clone())]),
    )?;
    fs::write(f.roots.ini.join("Fallout76Custom.ini"), "interrupted")?;
    fs::write(f.roots.game.join(&absent), "partial")?;
    assert!(edit(&f.roots, List).is_err());
    Journal::recover(&f.roots)?;
    Journal::recover(&f.roots)?;
    assert_eq!(
        fs::read_to_string(f.roots.ini.join("Fallout76Custom.ini"))?,
        INI
    );
    assert!(!f.roots.game.join(absent).exists());
    Ok(())
}
