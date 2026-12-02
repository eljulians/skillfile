/// Integration tests for directory-normalized skill deployment.
///
/// These tests verify that all skills (both single-file and directory-based)
/// deploy to a consistent directory layout format, as per the upstream plan:
/// - Single-file entries deploy as: ./.claude/skills/<name>/SKILL.md
/// - Directory entries deploy as: ./.claude/skills/<name>/...
///
/// This normalization ensures compatibility with tools like Copilot and Claude Code
/// that expect directory-based skill layouts.
use skillfile_functional_tests::sf;

fn cached_directory_fixture(root: &std::path::Path) {
    std::fs::write(
        root.join("Skillfile"),
        "install claude-code local\ninstall-path second skill ./second\n\
         github skill owner/repo skills/example\n",
    )
    .unwrap();
    std::fs::write(
        root.join("Skillfile.lock"),
        r#"{"github/skill/example":{"sha":"abc123abc123","raw_url":"https://api.github.com/repos/owner/repo/contents/skills/example?ref=abc123abc123"}}"#,
    )
    .unwrap();
    let cache = root.join(".skillfile/cache/skills/example");
    std::fs::create_dir_all(&cache).unwrap();
    std::fs::write(cache.join(".meta"), r#"{"sha":"abc123abc123"}"#).unwrap();
    std::fs::write(cache.join("SKILL.md"), "# Example\n").unwrap();
    std::fs::write(cache.join("helper.md"), "# Helper\n").unwrap();
    sf(root).arg("install").assert().success();
    let status = sf(root).arg("status").assert().success();
    let status = String::from_utf8_lossy(&status.get_output().stdout);
    assert!(!status.contains("[modified]"), "{status}");
}

#[test]
fn directory_file_set_changes_are_reported_and_refused_before_pinning() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    cached_directory_fixture(root);
    let primary = root.join(".claude/skills/example");
    let helper = primary.join("helper.md");
    let added = root.join("second/example/notes.bin");

    std::fs::remove_file(&helper).unwrap();
    std::fs::write(&added, [0xff]).unwrap();
    let status = sf(root).arg("status").assert().success();
    assert!(String::from_utf8_lossy(&status.get_output().stdout).contains("[modified]"));
    let diff = sf(root).args(["diff", "example"]).assert().success();
    let diff = String::from_utf8_lossy(&diff.get_output().stdout);
    assert!(
        diff.contains("claude-code (local) deleted helper.md"),
        "{diff}"
    );
    assert!(
        diff.contains("second skill (./second) added notes.bin"),
        "{diff}"
    );
    assert!(!diff.contains(".meta"), "{diff}");

    std::fs::remove_file(added).unwrap();
    std::fs::write(&helper, "# Modified helper\n").unwrap();
    sf(root).args(["pin", "example"]).assert().success();
    let patch = root.join(".skillfile/patches/skills/example/helper.md.patch");
    let saved = std::fs::read(&patch).unwrap();
    std::fs::remove_file(helper).unwrap();
    std::fs::write(primary.join("SKILL.md"), "# Another edit\n").unwrap();
    for args in [vec!["pin", "example"], vec!["pin", "example", "--dry-run"]] {
        let refused = sf(root).args(args).assert().failure();
        let error = String::from_utf8_lossy(&refused.get_output().stderr);
        assert!(
            error.contains("cannot pin added or deleted files"),
            "{error}"
        );
        assert!(error.contains("deleted helper.md"), "{error}");
    }
    assert_eq!(std::fs::read(patch).unwrap(), saved);
    assert!(!root
        .join(".skillfile/patches/skills/example/SKILL.md.patch")
        .exists());
}

#[test]
fn empty_installed_directory_and_absent_target_are_distinguished() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    cached_directory_fixture(root);
    let primary = root.join(".claude/skills/example");
    let secondary = root.join("second/example");

    for installed in [&primary, &secondary] {
        for file in std::fs::read_dir(installed).unwrap() {
            std::fs::remove_file(file.unwrap().path()).unwrap();
        }
    }
    std::fs::remove_dir(secondary).unwrap();
    let status = sf(root).arg("status").assert().success();
    let status = String::from_utf8_lossy(&status.get_output().stdout);
    assert!(status.contains("[modified]"), "{status}");
    assert!(status.contains("[partial install]"), "{status}");

    let diff = sf(root).args(["diff", "example"]).assert().success();
    let diff = String::from_utf8_lossy(&diff.get_output().stdout);
    assert!(
        diff.contains("claude-code (local) deleted SKILL.md"),
        "{diff}"
    );
    assert!(
        diff.contains("claude-code (local) deleted helper.md"),
        "{diff}"
    );
    assert!(!diff.contains("second"), "{diff}");
}

// ---------------------------------------------------------------------------
// Test 1: Single-file local entry deploys as directory
// ---------------------------------------------------------------------------

#[test]
fn install_local_file_entry_as_directory() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();

    // Create local skill file
    std::fs::create_dir_all(root.join("skills")).unwrap();
    std::fs::write(root.join("skills/my-skill.md"), "# My Skill\n").unwrap();

    std::fs::write(
        root.join("Skillfile"),
        "install  claude-code  local\n\
         local  skill  my-skill  skills/my-skill.md\n",
    )
    .unwrap();

    sf(root).arg("install").assert().success();

    // Single-file local entry MUST deploy as directory structure
    let deployed_skill = root.join(".claude/skills/my-skill/SKILL.md");
    assert!(
        deployed_skill.exists(),
        "local file entry must deploy as my-skill/SKILL.md"
    );
    assert_eq!(
        std::fs::read_to_string(&deployed_skill).unwrap(),
        "# My Skill\n"
    );

    // Flat .md file must NOT exist
    assert!(
        !root.join(".claude/skills/my-skill.md").exists(),
        "flat .md file must not exist for file-based local entry"
    );
}

// ---------------------------------------------------------------------------
// Test 2: Both Claude and Copilot platforms deploy as directories
// ---------------------------------------------------------------------------

#[test]
fn install_normalizes_both_platforms_to_directories() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();

    // Create local skill file
    std::fs::create_dir_all(root.join("skills")).unwrap();
    std::fs::write(root.join("skills/test.md"), "# Test\n").unwrap();

    std::fs::write(
        root.join("Skillfile"),
        "install  claude-code  local\n\
         install  copilot  local\n\
         local  skill  test  skills/test.md\n",
    )
    .unwrap();

    sf(root).arg("install").assert().success();

    // Both platforms normalize to directory structure
    assert!(root.join(".claude/skills/test/SKILL.md").exists());
    assert!(root.join(".github/skills/test/SKILL.md").exists());
}

// ---------------------------------------------------------------------------
// Test 3: Local directory entry still works with new normalization
// ---------------------------------------------------------------------------

#[test]
fn install_local_dir_entry_with_normalization() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();

    // Create a local skill directory with multiple files
    let skill_dir = root.join("skills/my-local-skill");
    std::fs::create_dir_all(&skill_dir).unwrap();
    std::fs::write(
        skill_dir.join("SKILL.md"),
        "# My Local Skill\n\nMain content.\n",
    )
    .unwrap();
    std::fs::write(skill_dir.join("extra.md"), "# Extra\n\nBonus content.\n").unwrap();

    std::fs::write(
        root.join("Skillfile"),
        "install  claude-code  local\n\
         local  skill  my-local-skill  skills/my-local-skill\n",
    )
    .unwrap();

    sf(root).arg("install").assert().success();

    // Directory entry still deploys as nested directory
    let deployed_dir = root.join(".claude/skills/my-local-skill");
    assert!(deployed_dir.is_dir());
    assert_eq!(
        std::fs::read_to_string(deployed_dir.join("SKILL.md")).unwrap(),
        "# My Local Skill\n\nMain content.\n"
    );
    assert_eq!(
        std::fs::read_to_string(deployed_dir.join("extra.md")).unwrap(),
        "# Extra\n\nBonus content.\n"
    );

    // Must NOT create spurious .md file
    assert!(!root.join(".claude/skills/my-local-skill.md").exists());
}

// ---------------------------------------------------------------------------
// Test 4: Mixed local file and directory entries normalize consistently
// ---------------------------------------------------------------------------

#[test]
fn install_mixed_local_entries_normalize_consistently() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();

    // Create a file entry
    std::fs::create_dir_all(root.join("skills")).unwrap();
    std::fs::write(root.join("skills/file-skill.md"), "# File Skill\n").unwrap();

    // Create a directory entry
    let dir_skill = root.join("skills/dir-skill");
    std::fs::create_dir_all(&dir_skill).unwrap();
    std::fs::write(dir_skill.join("SKILL.md"), "# Dir Skill\n").unwrap();

    std::fs::write(
        root.join("Skillfile"),
        "install  claude-code  local\n\
         local  skill  file-skill  skills/file-skill.md\n\
         local  skill  dir-skill  skills/dir-skill\n",
    )
    .unwrap();

    sf(root).arg("install").assert().success();

    // Both should be directories
    assert!(
        root.join(".claude/skills/file-skill/SKILL.md").exists(),
        "file entry should normalize to directory layout"
    );
    assert!(
        root.join(".claude/skills/dir-skill/SKILL.md").exists(),
        "dir entry should exist in directory layout"
    );

    // Neither should have flat .md files
    assert!(!root.join(".claude/skills/file-skill.md").exists());
    assert!(!root.join(".claude/skills/dir-skill.md").exists());
}

// ---------------------------------------------------------------------------
// Test 5: Re-installing over a legacy flat file removes the old orphan
// ---------------------------------------------------------------------------
//
// Simulates a project that was previously managed by an older version of
// skillfile which deployed skills as flat .md files (e.g. .claude/skills/my-skill.md).
// After upgrading and re-running `skillfile install`, the old flat file must be
// removed so agents that scan the directory broadly do not load both versions.

#[test]
fn install_removes_orphan_flat_file_on_migration() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();

    // Create local skill source
    std::fs::create_dir_all(root.join("skills")).unwrap();
    std::fs::write(root.join("skills/my-skill.md"), "# My Skill\n").unwrap();

    std::fs::write(
        root.join("Skillfile"),
        "install  claude-code  local\n\
         local  skill  my-skill  skills/my-skill.md\n",
    )
    .unwrap();

    // Pre-create the legacy flat file as if placed by an older skillfile version
    std::fs::create_dir_all(root.join(".claude/skills")).unwrap();
    std::fs::write(
        root.join(".claude/skills/my-skill.md"),
        "# My Skill (old flat version)\n",
    )
    .unwrap();

    sf(root).arg("install").assert().success();

    // New directory-layout file must be present
    assert!(
        root.join(".claude/skills/my-skill/SKILL.md").exists(),
        "skill must be deployed as directory layout"
    );

    // Legacy flat file must have been removed to prevent duplicate loading
    assert!(
        !root.join(".claude/skills/my-skill.md").exists(),
        "legacy flat .md file must be removed on migration"
    );
}
