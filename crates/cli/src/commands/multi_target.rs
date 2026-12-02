use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use skillfile_core::error::SkillfileError;
use skillfile_core::patch::{relative_file_key, text_content_eq, walkdir};

use crate::commands::installed_variants::{DirVariant, SingleFileVariant};

pub(crate) type DirContentMap = BTreeMap<String, String>;

pub(crate) struct SingleFileDiff<'a> {
    pub(crate) entry_name: &'a str,
    pub(crate) sha: &'a str,
    pub(crate) target_label: &'a str,
    pub(crate) upstream: &'a str,
    pub(crate) installed_text: &'a str,
}

pub(crate) fn divergent_targets_message(entry_name: &str, labels: &[String]) -> SkillfileError {
    SkillfileError::Manifest(format!(
        "'{entry_name}' has divergent edits across install targets: {} — reconcile them before pinning",
        labels.join(", ")
    ))
}

pub(crate) fn modified_single_file_variants<'a>(
    cache_text: &str,
    variants: &'a [SingleFileVariant],
) -> Vec<&'a SingleFileVariant> {
    variants
        .iter()
        .filter(|variant| !text_content_eq(&variant.content, cache_text))
        .collect()
}

pub(crate) fn format_single_file_diff(diff: &SingleFileDiff<'_>) -> String {
    similar::TextDiff::from_lines(diff.upstream, diff.installed_text)
        .unified_diff()
        .context_radius(3)
        .header(
            &format!("a/{}.md (upstream sha={})", diff.entry_name, diff.sha),
            &format!(
                "b/{}.md (installed: {})",
                diff.entry_name, diff.target_label
            ),
        )
        .to_string()
}

pub(crate) fn directory_cache_files(vdir: &Path) -> BTreeMap<String, PathBuf> {
    walkdir(vdir)
        .into_iter()
        .filter(|file| file.file_name().is_some_and(|name| name != ".meta"))
        .filter_map(|file| Some((relative_file_key(vdir, &file)?, file)))
        .collect()
}

pub(crate) fn directory_file_changes(
    cache_files: &BTreeMap<String, PathBuf>,
    variants: &[DirVariant],
) -> Vec<String> {
    let mut changes = Vec::new();
    if cache_files.is_empty() {
        return changes;
    }

    for variant in variants.iter().filter(|variant| variant.present) {
        let mut added: Vec<_> = variant
            .files
            .iter()
            .filter(|(filename, path)| {
                variant.mode.tracks_file(path) && !cache_files.contains_key(filename.as_str())
            })
            .map(|(filename, _)| filename)
            .collect();
        added.sort_unstable();
        changes.extend(
            added
                .into_iter()
                .map(|filename| format!("{} added {filename}", variant.label)),
        );
        let deleted = cache_files.iter().filter(|(filename, path)| {
            variant.mode.tracks_file(path) && !variant.files.contains_key(filename.as_str())
        });
        changes
            .extend(deleted.map(|(filename, _)| format!("{} deleted {filename}", variant.label)));
    }
    changes
}

pub(crate) fn modified_dir_content(
    cache_files: &BTreeMap<String, PathBuf>,
    variant: &DirVariant,
) -> Result<DirContentMap, SkillfileError> {
    let mut modified = BTreeMap::new();
    for (filename, cache_file) in cache_files {
        let Some(installed) = variant.files.get(filename) else {
            continue;
        };
        if !installed.exists() {
            continue;
        }
        let cache_text = std::fs::read_to_string(cache_file)?;
        let installed_text = std::fs::read_to_string(installed)?;
        if !text_content_eq(&installed_text, &cache_text) {
            modified.insert(filename.clone(), installed_text);
        }
    }
    Ok(modified)
}

pub(crate) fn dir_content_eq(left: &DirContentMap, right: &DirContentMap) -> bool {
    left.len() == right.len()
        && left.iter().all(|(filename, content)| {
            right
                .get(filename)
                .is_some_and(|other| text_content_eq(content, other))
        })
}

pub(crate) fn modified_dir_variants(
    cache_files: &BTreeMap<String, PathBuf>,
    variants: &[DirVariant],
) -> Result<Vec<(String, DirContentMap)>, SkillfileError> {
    let mut modified = Vec::new();
    for variant in variants {
        let changed = modified_dir_content(cache_files, variant)?;
        if !changed.is_empty() {
            modified.push((variant.label.clone(), changed));
        }
    }
    Ok(modified)
}
