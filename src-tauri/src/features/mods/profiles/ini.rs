use crate::features::resourcelists::ResourceList;
use anyhow::{Context, Result, ensure};
use ini::Ini;

pub struct ArchiveSetting<'a> {
    text: &'a str,
    key: &'a str,
    value: Option<std::ops::Range<usize>>,
    insert: Option<usize>,
    pub resources: ResourceList,
}

impl<'a> ArchiveSetting<'a> {
    pub fn read(text: &'a str, key: &'a str) -> Result<Self> {
        ensure!(
            matches!(key, "sResourceArchive2List" | "sResourceIndexFileList"),
            "Unsupported archive setting: {key}"
        );
        let bom = text.strip_prefix('\u{feff}').unwrap_or(text);
        ensure!(!bom.contains('\0'), "Unsupported INI encoding");
        let parsed = Ini::load_from_str(bom).context("Malformed custom INI")?;
        let resources = ResourceList::load_from_ini(&parsed, Some("Archive"), key);
        let mut result = Self {
            text,
            key,
            value: None,
            insert: None,
            resources,
        };
        let mut offset = text.len() - bom.len();
        let mut in_archive = false;
        for line in bom.split_inclusive('\n') {
            let body = line.trim_end_matches(['\r', '\n']);
            let trimmed = body.trim_start();
            if trimmed.starts_with('[') {
                let (name, _) = trimmed
                    .trim_start_matches('[')
                    .split_once(']')
                    .context("Malformed INI section")?;
                in_archive = name.trim().eq_ignore_ascii_case("Archive");
                if in_archive {
                    result.insert = Some(offset + line.len());
                }
            } else if in_archive
                && let Some((name, raw)) = body.split_once('=')
                && name.trim().eq_ignore_ascii_case(key)
            {
                ensure!(
                    result.value.is_none(),
                    "Duplicate [Archive] {key} entries. Resolve the duplicate before switching."
                );
                let comment = raw
                    .char_indices()
                    .find(|(i, c)| {
                        matches!(c, ';' | '#')
                            && (*i == 0 || raw[..*i].ends_with(char::is_whitespace))
                    })
                    .map_or(raw.len(), |(i, _)| i);
                let field = &raw[..comment];
                let start = offset + name.len() + 1;
                let lead = if field.trim().is_empty() {
                    0
                } else {
                    field.len() - field.trim_start().len()
                };
                result.value = Some(start + lead..start + field.trim_end().len());
            }
            offset += line.len();
        }
        Ok(result)
    }

    pub fn replace(&self, resources: &ResourceList) -> Result<String> {
        if self.resources.resources == resources.resources {
            return Ok(self.text.into());
        }
        let value = resources.serialize(",");
        let mut output = self.text.to_owned();
        if let Some(range) = &self.value {
            output.replace_range(range.clone(), &value);
        } else {
            let nl = if self.text.contains("\r\n") || self.text.is_empty() {
                "\r\n"
            } else {
                "\n"
            };
            let pos = self.insert.unwrap_or(output.len());
            let mut addition = String::new();
            if pos > 0 && !output[..pos].ends_with(['\n', '\u{feff}']) {
                addition.push_str(nl);
            }
            if self.insert.is_none() {
                addition.push_str("[Archive]");
                addition.push_str(nl);
            }
            addition.push_str(&format!("{}={value}{nl}", self.key));
            output.insert_str(pos, &addition);
        }
        let parsed = Self::verify(&output, self.key)?;
        ensure!(
            parsed.resources == resources.resources,
            "The requested archive names cannot be represented safely in the INI"
        );
        Ok(output)
    }

    fn verify(output: &str, key: &str) -> Result<ResourceList> {
        Ok(ResourceList::load_from_ini(
            &Ini::load_from_str(output.trim_start_matches('\u{feff}'))?,
            Some("Archive"),
            key,
        ))
    }
}
