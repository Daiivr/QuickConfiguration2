use crate::{
    commands::errors::{CommandError, CommandResult},
    features::{
        mods::{
            live_settings::{self, ModSettingsEdit, ModSettingsFiles},
            profiles::lock_library,
        },
        stores::profiles::models::json::Profile,
    },
};
use std::path::Path;
use tauri::async_runtime::spawn_blocking;

#[tauri::command]
#[specta::specta]
pub async fn mods_list_settings(profile: Profile, key: String) -> CommandResult<ModSettingsFiles> {
    spawn_blocking(move || {
        live_settings::list(
            Path::new(&profile.installation_path),
            Path::new(&profile.mods_path),
            &key,
        )
        .map_err(|e| CommandError::from(format!("{e:#}")))
    })
    .await?
}

#[tauri::command]
#[specta::specta]
pub async fn mods_edit_settings(
    profile: Profile,
    key: String,
    file: String,
    update: Option<ModSettingsEdit>,
) -> CommandResult<String> {
    spawn_blocking(move || {
        let _guard = lock_library(&profile.mods_path)?;
        live_settings::edit(
            Path::new(&profile.installation_path),
            Path::new(&profile.mods_path),
            &key,
            &file,
            update,
        )
        .map_err(|e| CommandError::from(format!("{e:#}")))
    })
    .await?
}
