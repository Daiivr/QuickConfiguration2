# Mod profiles

Open **Mods → Mod order**. Check the mods you want and choose **Manage profiles → Create profile**. Give the selection a name. Change the checkboxes and repeat to make another profile.

Choose a profile in the selector and click **Activate**. Activation deploys the selected mods in the current mod order, removes previously deployed files for disabled mods, and updates the selected archive list in the custom INI. The mod table opens in **Profile mods**, showing the enabled members of the active profile. Unchecking a mod hides it immediately. You can turn it back on in **All mods**. Use **Manage profiles → Save current selection** to keep your choices when you switch profiles. Choose **All mods** to browse your library or add mods to a selection. Search and the header checkbox apply to the visible rows. Activating a profile returns the table to **Profile mods**. Selecting a name lets you manage it before applying it.

**Save current selection** replaces a saved profile’s checkboxes after confirmation. **Duplicate** gives a copy its own ID. Renaming a profile keeps its ID. Deleting the active profile clears its indicator and leaves the deployed game files in place. Manual checkbox edits show a modified indicator until you save the selection or activate another profile.

The global enable switch is captured along with individual checkboxes. A profile saved with that switch off removes the managed deployment when activated. Profiles share the installed files, mod metadata, load order, and deployment options of the game’s mod library. The usual copy method, archive insertion position, and option to keep user-edited mod configuration files still apply. Manually installed archives outside the managed library remain in the resource list.

## Storage

Each configured mods directory contains a `.mod-profiles` folder. Its UTF-8 `profiles.json` contains a schema version, the active profile ID (or `null`), and an array of profiles. Each profile stores its ID, display name, global `enabled` flag, and `selected` map. The map keys are QuickConfiguration2’s stable mod IDs. Values are their last recorded display names. Every installed mod absent from the map is disabled on activation.

A missing selected mod stops activation and identifies the missing entry. The saved selection survives so you can reinstall the mod with its original library ID. When a reinstall creates a new ID, create a replacement profile from the current checkboxes. The original profile remains available until you delete it.

## Editing mod settings while playing

In **Mods → Mod order**, select the mod and choose **Edit settings** in its details. After deployment, the editor shows the settings file in the game folder. If the mod includes several settings files, choose one from the file selector. For imported archives such as `HUDChallenges.ba2`, the editor can also find an existing `HUDChallenges.json` beside the archive.

Save your edit while the game is open. Mods that support live reloading pick up the change on their own schedule. Keep **Mods → Settings → Keep config files** enabled to preserve edited game files across deployments. If another program edits the file while the editor is open, use **Reload from disk** before making a new edit.

When a ZIP contains a BA2 and loose settings inside a single enclosing folder, the installer recognizes the mod layout and keeps those files together. Some older installations packed the settings inside a BA2 instead. For general-format version 1 BA2 archives deployed in `Data`, **Edit settings** can also find top-level settings by their filename inside the archive. Opening one creates a loose copy in `Data` if needed. An existing loose settings file takes precedence in the editor.

## Backups and recovery

Close Fallout 76 before switching. The app checks the game installation and INI directory, validates deployment paths and profile data, and reads the archive setting from disk. It patches that setting in the custom INI and atomically replaces the file. UTF-8 comments, unrelated values, line endings and a leading byte-order mark are preserved. Ambiguous duplicate archive settings, malformed input and unsupported encodings produce an error. A missing custom INI can be created in a validated configuration directory.

Before writing game files, the app backs up affected files, existing `.old` originals, mod metadata and configuration into `.mod-profiles/backups/<id>/`. Keep free space for the files affected by a switch. Each manifest records the original paths relative to their roots and which files were absent. A `pending` marker makes an interrupted transaction recoverable. The app attempts rollback on an error and retries pending recovery when the same installation’s INI files next load. If a file is locked, close the program holding it and reopen QuickConfiguration2.

The IDs in `latest-switch` and `latest-resources` identify the most recent completed backup for each operation. To undo a completed switch, close the game and app, preserve any later edits you want to keep, then copy `latest-switch` to a new file named `pending` in the same folder. Reopen the app with the same game and mod-library paths and open **Mods**. Recovery restores the files and profile catalog to their state before that switch. Leave an existing `pending` file in place until its recovery finishes.

A malformed catalog is kept on disk. **Restore previous profile catalog** validates `profiles.previous.json`, preserves the damaged catalog under a separate name, and restores the previous list. You can then activate the desired profile.
