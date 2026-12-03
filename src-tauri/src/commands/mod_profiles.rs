use crate::commands::errors::{CommandError, CommandResult};
use crate::features::{
    mods::{
        models::json::ManagedMods,
        profiles::{
            self, PROFILE_LOCK, Roots,
            catalog::{ModProfileCatalog, ModProfileEdit},
        },
    },
    resourcelists::ResourceList,
    stores::{
        ini::IniFiles, profiles::models::json::Profile, settings::models::ModManagerSettings,
    },
};
use anyhow::{Context, Result};
use tauri::{State, async_runtime::spawn_blocking};

fn exclusive<T>(operation: impl FnOnce() -> Result<T>) -> CommandResult<T> {
    let _guard = PROFILE_LOCK.try_lock().map_err(|_| {
        CommandError::from("Another mod operation is running. Try again when it finishes.")
    })?;
    operation().map_err(|e| {
        log::error!("Mod profile operation failed: {e:#}");
        CommandError::from(format!("{e:#}"))
    })
}

#[tauri::command]
#[specta::specta]
pub async fn edit_mod_profiles(
    profile: Profile,
    change: ModProfileEdit,
) -> CommandResult<ModProfileCatalog> {
    spawn_blocking(move || exclusive(|| profiles::edit(&Roots::new(&profile)?, change))).await?
}

#[tauri::command]
#[specta::specta]
pub async fn activate_mod_profile(
    profile: Profile,
    id: String,
    settings: ModManagerSettings,
    bypass_readonly: bool,
    state: State<'_, IniFiles>,
) -> CommandResult<(ModProfileCatalog, ManagedMods, ResourceList)> {
    let custom = state.custom.clone();
    spawn_blocking(move || {
        exclusive(|| {
            profiles::guard_game(&profile)?;
            let mut cache = custom.lock().ok().context("Custom INI cache unavailable")?;
            let (catalog, managed, resources, ini) =
                profiles::activate(&Roots::new(&profile)?, &id, &settings, bypass_readonly)?;
            *cache = ini;
            Ok((catalog, managed, resources))
        })
    })
    .await?
}

#[tauri::command]
#[specta::specta]
pub async fn update_mod_from_file(
    profile: Profile,
    key: String,
    file_path: String,
    version: Option<String>,
    settings: ModManagerSettings,
    bypass_readonly: bool,
    state: State<'_, IniFiles>,
) -> CommandResult<(ModProfileCatalog, ManagedMods, ResourceList)> {
    let custom = state.custom.clone();
    spawn_blocking(move || {
        exclusive(|| {
            profiles::guard_game(&profile)?;
            let mut cache = custom.lock().ok().context("Custom INI cache unavailable")?;
            let (catalog, managed, resources, ini) = profiles::update_from_file(
                &Roots::new(&profile)?,
                &key,
                std::path::Path::new(&file_path),
                version,
                &settings,
                bypass_readonly,
            )?;
            *cache = ini;
            Ok((catalog, managed, resources))
        })
    })
    .await?
}

#[tauri::command]
#[specta::specta]
pub async fn save_mod_resource_list(
    profile: Profile,
    key: String,
    resources: ResourceList,
    bypass_readonly: bool,
    state: State<'_, IniFiles>,
) -> CommandResult<()> {
    let custom = state.custom.clone();
    spawn_blocking(move || {
        exclusive(|| {
            let mut cache = custom.lock().ok().context("Custom INI cache unavailable")?;
            profiles::save_resources(&Roots::new(&profile)?, &key, &resources, bypass_readonly)?;
            resources.save_to_ini(&mut cache, Some("Archive"), &key);
            Ok(())
        })
    })
    .await?
}

#[tauri::command]
#[specta::specta]
pub async fn recover_mod_profile(profile: Profile) -> CommandResult<bool> {
    spawn_blocking(move || exclusive(|| profiles::recover_if_pending(&profile))).await?
}
