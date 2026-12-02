use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;

use skillfile_core::error::SkillfileError;
use skillfile_core::models::{EntityType, Entry, InstallTarget, Manifest};
use skillfile_core::parser::{
    parse_manifest_text, strip_inline_comment, ManifestLineNumbers, ParseResult, MANIFEST_NAME,
};
use skillfile_sources::strategy::format_parts;

const INSTALL_COMMENT: &str = "# install  <platform>  <scope>";
const INSTALL_PATH_COMMENT: &str = "# install-path  <tool-name>  <entity-type>  <path>";
const AGENT_COMMENTS: [&str; 2] = [
    "# --- Agents ---",
    "# github  agent  [name]  <owner/repo[@ref]>  <path-or-dir>  [ref]",
];
const SKILL_COMMENTS: [&str; 2] = [
    "# --- Skills ---",
    "# github  skill  [name]  <owner/repo[@ref]>  <path-or-dir>  [ref]",
];

fn section_headers(entity_type: EntityType) -> &'static [&'static str; 2] {
    match entity_type {
        EntityType::Agent => &AGENT_COMMENTS,
        EntityType::Skill => &SKILL_COMMENTS,
    }
}

fn install_headers(manifest: &Manifest) -> Vec<&'static str> {
    let mut headers = Vec::new();
    if manifest
        .install_targets
        .iter()
        .any(|target| matches!(target, InstallTarget::Platform { .. }))
    {
        headers.push(INSTALL_COMMENT);
    }
    if manifest
        .install_targets
        .iter()
        .any(|target| matches!(target, InstallTarget::Path { .. }))
    {
        headers.push(INSTALL_PATH_COMMENT);
    }
    headers
}

pub fn format_line(entry: &Entry) -> String {
    let mut parts = vec![
        entry.source_type().to_string(),
        entry.entity_type.to_string(),
    ];
    parts.extend(format_parts(entry));
    parts.join("  ")
}

fn sort_key(entry: &Entry) -> (String, String, String) {
    let source_type = entry.source_type().to_string();
    let (repo, path) = match &entry.source {
        skillfile_core::models::SourceFields::Github {
            owner_repo,
            path_in_repo,
            ..
        }
        | skillfile_core::models::SourceFields::Gitlab {
            owner_repo,
            path_in_repo,
            ..
        } => (owner_repo.clone(), path_in_repo.clone()),
        skillfile_core::models::SourceFields::Local { path } => (String::new(), path.clone()),
        skillfile_core::models::SourceFields::Url { url } => (String::new(), url.clone()),
    };
    (source_type, repo, path)
}

fn entry_repo_key(entry: &Entry) -> (String, String) {
    let repo = match &entry.source {
        skillfile_core::models::SourceFields::Github { owner_repo, .. }
        | skillfile_core::models::SourceFields::Gitlab { owner_repo, .. } => owner_repo.clone(),
        _ => String::new(),
    };
    (entry.source_type().to_string(), repo)
}

fn flush_group<'a>(groups: &mut Vec<Vec<&'a Entry>>, current_group: &mut Vec<&'a Entry>) {
    if !current_group.is_empty() {
        groups.push(std::mem::take(current_group));
    }
}

/// Split sorted entries into sub-lists by (source_type, owner_repo).
fn group_by_repo<'a>(entries: &'a [&'a Entry]) -> Vec<Vec<&'a Entry>> {
    let mut groups: Vec<Vec<&Entry>> = Vec::new();
    let mut current_key: Option<(String, String)> = None;
    let mut current_group: Vec<&Entry> = Vec::new();

    for entry in entries {
        let key = entry_repo_key(entry);
        if current_key.as_ref() != Some(&key) {
            flush_group(&mut groups, &mut current_group);
            current_key = Some(key);
        }
        current_group.push(entry);
    }
    flush_group(&mut groups, &mut current_group);
    groups
}

#[derive(Default)]
struct ManifestComments<'a> {
    attached: HashMap<String, VecDeque<LineComments<'a>>>,
    other_lines: Vec<&'a str>,
}

struct LineComments<'a> {
    leading: Vec<&'a str>,
    inline: &'a str,
}

impl ManifestComments<'_> {
    fn push_line(&mut self, lines: &mut Vec<String>, mut line: String) {
        let Some(note) = self.attached.get_mut(&line).and_then(VecDeque::pop_front) else {
            lines.push(line);
            return;
        };
        lines.extend(note.leading.into_iter().map(str::to_owned));
        if !note.inline.is_empty() {
            line.push_str("  ");
            line.push_str(note.inline);
        }
        lines.push(line);
    }
}

fn generated_install_comment_count(
    source: &[&str],
    manifest: &Manifest,
    positions: &ManifestLineNumbers,
) -> usize {
    let Some(first_target) = positions.install_targets.first() else {
        return 0;
    };
    let headers = install_headers(manifest);
    source[..first_target - 1]
        .strip_prefix(headers.as_slice())
        .filter(|comments| {
            comments
                .iter()
                .all(|line| line.trim_start().starts_with('#'))
        })
        .map_or(0, |_| headers.len())
}

fn generated_section_heading(source: &[&str], position: usize, kind: EntityType) -> Option<usize> {
    // The generated heading and syntax hint have a blank line on each side.
    // User comments may follow the second blank before the first entry.
    let prefix = &source[..position - 1];
    let end = prefix
        .iter()
        .rposition(|line| !line.trim_start().starts_with('#'))?
        + 1;
    let start = end.checked_sub(4)?;
    let [heading, syntax] = *section_headers(kind);
    (source[start..end] == ["", heading, syntax, ""]).then_some(start + 1)
}

fn generated_comment_positions(
    source: &[&str],
    manifest: &Manifest,
    positions: &ManifestLineNumbers,
) -> HashSet<usize> {
    let mut generated =
        (0..generated_install_comment_count(source, manifest, positions)).collect::<HashSet<_>>();
    for &kind in EntityType::ALL {
        let first_entry = manifest
            .entries
            .iter()
            .zip(&positions.entries)
            .find(|(entry, _)| entry.entity_type == kind);
        if let Some(heading) =
            first_entry.and_then(|(_, &position)| generated_section_heading(source, position, kind))
        {
            generated.extend(heading..heading + 2);
        }
    }
    generated
}

fn collect_comments<'a>(
    text: &'a str,
    parsed: &Manifest,
    positions: ManifestLineNumbers,
) -> ManifestComments<'a> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let source: Vec<_> = text.lines().collect();
    let generated = generated_comment_positions(&source, parsed, &positions);
    let mut recognized: HashMap<_, _> = positions
        .entries
        .into_iter()
        .zip(parsed.entries.iter().map(format_line))
        .collect();
    recognized.extend(
        positions.install_targets.into_iter().zip(
            parsed
                .install_targets
                .iter()
                .map(InstallTarget::manifest_line),
        ),
    );
    let mut comments = ManifestComments::default();
    let mut pending = Vec::new();
    for (index, line) in source.into_iter().enumerate() {
        let trimmed = line.trim();
        if generated.contains(&index) {
            continue;
        }
        if trimmed.starts_with('#') {
            pending.push(line);
            continue;
        }
        if let Some(identity) = recognized.remove(&(index + 1)) {
            let command = strip_inline_comment(line);
            comments
                .attached
                .entry(identity)
                .or_default()
                .push_back(LineComments {
                    leading: std::mem::take(&mut pending),
                    inline: line[command.len()..].trim_start(),
                });
            continue;
        }
        // Preserve rejected statements and comments that have no statement to follow.
        comments.other_lines.append(&mut pending);
        if !trimmed.is_empty() {
            comments.other_lines.push(line);
        } else if comments
            .other_lines
            .last()
            .is_some_and(|last| !last.is_empty())
        {
            comments.other_lines.push("");
        }
    }
    comments.other_lines.append(&mut pending);
    if comments.other_lines.last() == Some(&"") {
        comments.other_lines.pop();
    }
    comments
}

fn push_repo_group(
    lines: &mut Vec<String>,
    repo_group: &[&Entry],
    comments: &mut ManifestComments<'_>,
) {
    lines.push(String::new());
    for entry in repo_group {
        comments.push_line(lines, format_line(entry));
    }
}

pub fn sorted_manifest_text(manifest: &Manifest, raw_text: &str) -> String {
    let (parsed, positions) = parse_manifest_text(raw_text);
    render_manifest(
        manifest,
        collect_comments(raw_text, &parsed.manifest, positions),
    )
}

pub(super) fn format_manifest_text(raw_text: &str) -> (String, ParseResult) {
    let (parsed, positions) = parse_manifest_text(raw_text);
    let comments = collect_comments(raw_text, &parsed.manifest, positions);
    (render_manifest(&parsed.manifest, comments), parsed)
}

fn render_manifest(manifest: &Manifest, mut comments: ManifestComments<'_>) -> String {
    let mut lines: Vec<String> = Vec::new();

    lines.extend(install_headers(manifest).into_iter().map(str::to_owned));
    for target in &manifest.install_targets {
        comments.push_line(&mut lines, target.manifest_line());
    }

    let mut agents: Vec<&Entry> = manifest
        .entries
        .iter()
        .filter(|e| e.entity_type == EntityType::Agent)
        .collect();
    agents.sort_by_key(|e| sort_key(e));

    let mut skills: Vec<&Entry> = manifest
        .entries
        .iter()
        .filter(|e| e.entity_type == EntityType::Skill)
        .collect();
    skills.sort_by_key(|e| sort_key(e));

    for (entity_type, group) in [(EntityType::Agent, agents), (EntityType::Skill, skills)] {
        if group.is_empty() {
            continue;
        }
        lines.push(String::new());
        lines.extend(
            section_headers(entity_type)
                .iter()
                .map(|&header| header.to_owned()),
        );
        for repo_group in group_by_repo(&group) {
            push_repo_group(&mut lines, &repo_group, &mut comments);
        }
    }

    if !comments.other_lines.is_empty() {
        if !lines.is_empty() {
            lines.push(String::new());
        }
        lines.extend(comments.other_lines.into_iter().map(str::to_owned));
    }

    lines.join("\n") + "\n"
}

pub fn cmd_format(repo_root: &Path, dry_run: bool) -> Result<(), SkillfileError> {
    let manifest_path = repo_root.join(MANIFEST_NAME);
    if !manifest_path.exists() {
        return Err(SkillfileError::Manifest(format!(
            "{MANIFEST_NAME} not found in {}. Create one and run `skillfile init`.",
            repo_root.display()
        )));
    }

    let raw_text = std::fs::read_to_string(&manifest_path)?;
    let (text, result) = format_manifest_text(&raw_text);
    for warning in result.warnings {
        eprintln!("{warning}");
    }

    if dry_run {
        print!("{text}");
        return Ok(());
    }

    std::fs::write(&manifest_path, &text)?;
    let n = result.manifest.entries.len();
    let word = if n == 1 { "entry" } else { "entries" };
    println!("Formatted {n} {word}.");

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use skillfile_core::models::{InstallTarget, Scope, SourceFields};
    use skillfile_core::parser::parse_manifest;

    fn write_manifest(dir: &Path, content: &str) {
        std::fs::write(dir.join(MANIFEST_NAME), content).unwrap();
    }

    fn gh(entity_type: EntityType, owner_repo: &str, path: &str) -> Entry {
        let name = path
            .rsplit('/')
            .next()
            .unwrap_or(path)
            .trim_end_matches(".md");
        Entry {
            entity_type,
            name: name.to_string(),
            source: SourceFields::Github {
                owner_repo: owner_repo.into(),
                path_in_repo: path.into(),
                ref_: "main".into(),
            },
        }
    }

    fn itarget(adapter: &str, scope: Scope) -> InstallTarget {
        InstallTarget::platform(adapter, scope)
    }

    #[test]
    fn install_comment_generated() {
        let manifest = Manifest {
            entries: vec![gh(EntityType::Skill, "a/repo", "a.md")],
            install_targets: vec![itarget("claude-code", Scope::Global)],
        };
        let text = sorted_manifest_text(
            &manifest,
            "install  claude-code  global\ngithub  skill  a/repo  a.md\n",
        );
        assert!(text.contains("# install  <platform>  <scope>"));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "# install  <platform>  <scope>");
        assert_eq!(lines[1], "install  claude-code  global");
    }

    #[test]
    fn agents_section_header_generated() {
        let manifest = Manifest {
            entries: vec![gh(EntityType::Agent, "owner/repo", "agent.md")],
            ..Manifest::default()
        };
        let text = sorted_manifest_text(&manifest, "github  agent  owner/repo  agent.md\n");
        assert!(text.contains("# --- Agents ---"));
    }

    #[test]
    fn skills_section_header_generated() {
        let manifest = Manifest {
            entries: vec![gh(EntityType::Skill, "owner/repo", "skill.md")],
            ..Manifest::default()
        };
        let text = sorted_manifest_text(&manifest, "github  skill  owner/repo  skill.md\n");
        assert!(text.contains("# --- Skills ---"));
    }

    #[test]
    fn section_format_hint_generated() {
        let manifest = Manifest {
            entries: vec![
                gh(EntityType::Agent, "owner/repo", "agent.md"),
                gh(EntityType::Skill, "owner/repo", "skill.md"),
            ],
            ..Manifest::default()
        };
        let text = sorted_manifest_text(
            &manifest,
            "github  agent  owner/repo  agent.md\ngithub  skill  owner/repo  skill.md\n",
        );
        assert!(text.contains("# github  agent  [name]  <owner/repo[@ref]>  <path-or-dir>  [ref]"));
        assert!(text.contains("# github  skill  [name]  <owner/repo[@ref]>  <path-or-dir>  [ref]"));
    }

    #[test]
    fn no_install_section_when_no_targets() {
        let manifest = Manifest {
            entries: vec![gh(EntityType::Skill, "a/repo", "a.md")],
            ..Manifest::default()
        };
        let text = sorted_manifest_text(&manifest, "github  skill  a/repo  a.md\n");
        assert!(!text.contains("install"));
    }

    #[test]
    fn entries_grouped_by_repo_with_blank_lines() {
        let manifest = Manifest {
            entries: vec![
                gh(EntityType::Skill, "b/repo", "b.md"),
                gh(EntityType::Skill, "a/repo", "a.md"),
                gh(EntityType::Skill, "a/repo", "z.md"),
            ],
            ..Manifest::default()
        };
        let text = sorted_manifest_text(
            &manifest,
            "github  skill  b/repo  b.md\ngithub  skill  a/repo  a.md\ngithub  skill  a/repo  z.md\n",
        );
        let lines: Vec<&str> = text.lines().collect();
        let skill_lines: Vec<&&str> = lines
            .iter()
            .filter(|l| l.starts_with("github  skill"))
            .collect();
        assert_eq!(*skill_lines[0], "github  skill  a/repo  a.md");
        assert_eq!(*skill_lines[1], "github  skill  a/repo  z.md");
        assert_eq!(*skill_lines[2], "github  skill  b/repo  b.md");
    }

    #[test]
    fn agents_before_skills() {
        let manifest = Manifest {
            entries: vec![
                gh(EntityType::Skill, "owner/repo", "skill.md"),
                gh(EntityType::Agent, "owner/repo", "agent.md"),
            ],
            ..Manifest::default()
        };
        let text = sorted_manifest_text(
            &manifest,
            "github  skill  owner/repo  skill.md\ngithub  agent  owner/repo  agent.md\n",
        );
        assert!(text.find("# --- Agents ---").unwrap() < text.find("# --- Skills ---").unwrap());
    }

    #[test]
    fn entry_adjacent_comment_preserved() {
        let manifest = Manifest {
            entries: vec![
                gh(EntityType::Skill, "z/repo", "z.md"),
                gh(EntityType::Skill, "a/repo", "a.md"),
            ],
            ..Manifest::default()
        };
        let text = sorted_manifest_text(
            &manifest,
            "github  skill  z/repo  z.md\n# my annotation\ngithub  skill  a/repo  a.md\n",
        );
        let lines: Vec<&str> = text.lines().collect();
        let idx = lines.iter().position(|l| *l == "# my annotation").unwrap();
        assert_eq!(lines[idx + 1], "github  skill  a/repo  a.md");
    }

    #[test]
    fn standalone_comment_is_preserved() {
        let manifest = Manifest {
            entries: vec![
                gh(EntityType::Skill, "b/repo", "b.md"),
                gh(EntityType::Skill, "a/repo", "a.md"),
            ],
            ..Manifest::default()
        };
        let text = sorted_manifest_text(
            &manifest,
            "# old section header\n\ngithub  skill  b/repo  b.md\ngithub  skill  a/repo  a.md\n",
        );
        assert!(text.contains("old section header"));
    }

    #[test]
    fn repeated_statements_keep_their_own_comments() {
        let original = concat!(
            "# install note\ninstall\tcodex\tlocal # target note\n",
            "# first\nlocal skill nested/s.md # first inline\n",
            "# second\nlocal  skill  s  nested/s.md # second inline\n",
        );
        let (text, parsed) = format_manifest_text(original);
        assert!(text.contains("# install note\ninstall  codex  local  # target note"));
        assert!(text.contains(concat!(
            "# first\nlocal  skill  nested/s.md  # first inline\n",
            "# second\nlocal  skill  nested/s.md  # second inline\n",
        )));
        assert_eq!(parsed.warnings.len(), 1);
        assert_eq!(format_manifest_text(&text).0, text);
    }

    #[test]
    fn cmd_format_rewrites_file() {
        let dir = tempfile::tempdir().unwrap();
        write_manifest(
            dir.path(),
            "github  skill  z/repo  z.md\ngithub  skill  a/repo  a.md\n",
        );
        cmd_format(dir.path(), false).unwrap();
        let text = std::fs::read_to_string(dir.path().join(MANIFEST_NAME)).unwrap();
        let skill_lines: Vec<&str> = text.lines().filter(|l| l.starts_with("github")).collect();
        assert_eq!(skill_lines[0], "github  skill  a/repo  a.md");
        assert_eq!(skill_lines[1], "github  skill  z/repo  z.md");
    }

    #[test]
    fn cmd_format_preserves_quoted_install_path_tool_name() {
        let dir = tempfile::tempdir().unwrap();
        write_manifest(dir.path(), "install-path  \"my tool\"  skill  ./out\n");
        cmd_format(dir.path(), false).unwrap();
        let text = std::fs::read_to_string(dir.path().join(MANIFEST_NAME)).unwrap();
        assert!(text.contains("install-path  'my tool'  skill  ./out"));
    }

    #[test]
    fn cmd_format_preserves_quoted_local_path() {
        let dir = tempfile::tempdir().unwrap();
        write_manifest(
            dir.path(),
            "local  skill  commit  \"my skills/git commit.md\"\n",
        );

        cmd_format(dir.path(), false).unwrap();

        let text = std::fs::read_to_string(dir.path().join(MANIFEST_NAME)).unwrap();
        assert!(text.contains("local  skill  commit  'my skills/git commit.md'"));
    }

    #[test]
    fn cmd_format_round_trips_shell_sensitive_local_paths() {
        for (name, quoted_path, expected_path) in [
            ("windows", r"'C:\skills\win.md'", r"C:\skills\win.md"),
            ("single-quote", r#""skills/it's.md""#, "skills/it's.md"),
            (
                "double-quote",
                r#"'skills/"quoted".md'"#,
                r#"skills/"quoted".md"#,
            ),
        ] {
            let dir = tempfile::tempdir().unwrap();
            write_manifest(
                dir.path(),
                &format!("local  skill  {name}  {quoted_path}\n"),
            );

            cmd_format(dir.path(), false).unwrap();

            let result = parse_manifest(&dir.path().join(MANIFEST_NAME)).unwrap();
            assert_eq!(
                result.manifest.entries[0].source.as_local(),
                Some(expected_path)
            );
        }
    }

    #[test]
    fn cmd_format_dry_run_does_not_write() {
        let dir = tempfile::tempdir().unwrap();
        let original = "github  skill  z/repo  z.md\ngithub  skill  a/repo  a.md\n";
        write_manifest(dir.path(), original);
        cmd_format(dir.path(), true).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join(MANIFEST_NAME)).unwrap(),
            original
        );
    }

    #[test]
    fn cmd_format_no_manifest() {
        let dir = tempfile::tempdir().unwrap();
        let result = cmd_format(dir.path(), false);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("not found"));
    }
}
