use super::{MAX_SIZE, is_config};
use crate::utils::fs_util::is_filename_valid;
use anyhow::{Result, ensure};
use flate2::read::ZlibDecoder;
use std::{
    fs::File,
    io::{BufReader, ErrorKind, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

pub(super) struct PackedSetting {
    archive: PathBuf,
    record: u64,
}

fn bytes<const N: usize>(reader: &mut impl Read) -> std::io::Result<[u8; N]> {
    let mut value = [0; N];
    reader.read_exact(&mut value)?;
    Ok(value)
}

pub(super) fn settings(archive: &Path) -> Result<Vec<(String, PackedSetting)>> {
    let file = File::open(archive)?;
    let size = file.metadata()?.len();
    let mut reader = BufReader::new(file);
    if size < 24 || &bytes::<12>(&mut reader)? != b"BTDX\x01\0\0\0GNRL" {
        return Ok(Vec::new());
    }
    let count = u32::from_le_bytes(bytes(&mut reader)?);
    let names = u64::from_le_bytes(bytes(&mut reader)?);
    if names < 24 + u64::from(count) * 36 || names >= size {
        return Ok(Vec::new());
    }
    reader.seek(SeekFrom::Start(names))?;
    let mut found = Vec::new();
    for index in 0..count {
        let len = u16::from_le_bytes(bytes(&mut reader)?) as usize;
        let mut name = vec![0; len];
        reader.read_exact(&mut name)?;
        let Ok(name) = String::from_utf8(name) else {
            continue;
        };
        if !name.contains(['/', '\\', ':'])
            && is_filename_valid(&name)
            && is_config(Path::new(&name))
        {
            found.push((
                name,
                PackedSetting {
                    archive: archive.to_owned(),
                    record: 24 + u64::from(index) * 36,
                },
            ));
        }
    }
    Ok(found)
}

impl PackedSetting {
    pub(super) fn create_loose(&self, target: &Path) -> Result<()> {
        let mut archive = File::open(&self.archive)?;
        archive.seek(SeekFrom::Start(self.record + 16))?;
        let offset = u64::from_le_bytes(bytes(&mut archive)?);
        let packed = u32::from_le_bytes(bytes(&mut archive)?);
        let size = u32::from_le_bytes(bytes(&mut archive)?) as usize;
        ensure!(size <= MAX_SIZE, "Packed settings file exceeds 8 MiB");
        archive.seek(SeekFrom::Start(offset))?;
        let mut text = String::new();
        if packed == 0 {
            archive.take(size as u64).read_to_string(&mut text)?;
        } else {
            ZlibDecoder::new(archive.take(u64::from(packed)))
                .take(size as u64 + 1)
                .read_to_string(&mut text)?;
        }
        ensure!(
            text.len() == size && !text.contains('\0'),
            "Invalid packed settings file"
        );
        let mut tmp = tempfile::NamedTempFile::new_in(
            target
                .parent()
                .ok_or_else(|| anyhow::anyhow!("Missing settings directory"))?,
        )?;
        use std::io::Write;
        tmp.write_all(text.as_bytes())?;
        tmp.as_file().sync_all()?;
        match tmp.persist_noclobber(target) {
            Ok(_) => Ok(()),
            Err(e) if e.error.kind() == ErrorKind::AlreadyExists => Ok(()),
            Err(e) => Err(e.error.into()),
        }
    }
}
