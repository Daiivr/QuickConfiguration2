use crate::utils::fs_util;
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    io::{ErrorKind, Write},
    path::{Component, Path, PathBuf},
};
use tempfile::NamedTempFile;

pub fn optional_read(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(data) => Ok(Some(data)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("Reading {}", path.display())),
    }
}

pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(metadata) = metadata(path)? {
        ensure!(
            metadata.is_file() && !metadata.permissions().readonly(),
            "Cannot replace {}",
            path.display()
        );
    }
    let mut tmp = NamedTempFile::new_in(path.parent().context("Missing parent")?)?;
    tmp.write_all(bytes)?;
    if let Some(existing) = metadata(path)? {
        tmp.as_file().set_permissions(existing.permissions())?;
    }
    tmp.as_file().sync_all()?;
    tmp.persist(path)
        .with_context(|| format!("Replacing {}", path.display()))?;
    Ok(())
}

pub fn write_ini(path: &Path, bytes: &[u8], bypass_readonly: bool) -> Result<()> {
    let readonly = metadata(path)?
        .map(|m| m.permissions())
        .filter(|p| p.readonly());
    if bypass_readonly && let Some(original) = readonly {
        #[cfg(windows)]
        fs_util::set_file_readonly(path, false)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(path, fs::Permissions::from_mode(original.mode() | 0o200))?;
        }
        let result = atomic_write(path, bytes);
        fs::set_permissions(path, original)?;
        result
    } else {
        atomic_write(path, bytes)
    }
}

pub fn metadata(path: &Path) -> Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(m) => Ok(Some(m)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| path.display().to_string()),
    }
}

pub fn is_link(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        m.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        m.is_symlink()
    }
}

pub fn relative(value: &Path) -> Result<PathBuf> {
    let value = value
        .to_str()
        .context("Non-UTF-8 mod path")?
        .replace('\\', "/");
    ensure!(
        !value.starts_with('/') && !value.contains(':'),
        "Invalid relative path {value}"
    );
    let mut path = PathBuf::new();
    for part in Path::new(&value).components() {
        match part {
            Component::CurDir => (),
            Component::Normal(name) if name.to_str().is_some_and(fs_util::is_filename_valid) => {
                path.push(name)
            }
            _ => anyhow::bail!("Invalid relative path {value}"),
        }
    }
    Ok(path)
}

pub fn checked(root: &Path, rel: &Path, allow_file_link: bool) -> Result<PathBuf> {
    let rel = relative(rel)?;
    let target = root.join(&rel);
    let mut current = root.to_owned();
    for part in rel.components() {
        current.push(part);
        if let Some(m) = metadata(&current)? {
            ensure!(
                !is_link(&m) || (allow_file_link && current == target && m.is_symlink()),
                "Linked path is unsafe here: {}",
                current.display()
            );
        }
    }
    Ok(target)
}

pub fn same_or_below(path: &Path, root: &Path) -> bool {
    #[cfg(windows)]
    {
        Path::new(&path.to_string_lossy().to_lowercase())
            .starts_with(root.to_string_lossy().to_lowercase())
    }
    #[cfg(not(windows))]
    {
        path.starts_with(root)
    }
}
