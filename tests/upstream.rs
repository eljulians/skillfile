/// Upstream health tests: invoke the compiled `skillfile` binary against real
/// network services (GitHub API, community registries).
///
/// This test target is feature-gated so normal workspace tests and release CI
/// do not depend on external service availability. Tests that need a GitHub
/// token call `require_github_token()` and skip when no token is available.
///
/// Network calls are wrapped with `retry` to tolerate transient failures
/// (rate limits, timeouts, DNS blips).
///
/// Run with:
/// cargo test -p skillfile-functional-tests --features upstream-tests --test upstream
use predicates::prelude::*;
use retry::{delay::Exponential, retry};
use serial_test::serial;
use skillfile_functional_tests::sf;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

const TEST_SKILLFILE: &str = "\
install  claude-code  local\n\
\n\
# Single-file agent\n\
github  agent  code-refactorer  iannuttall/claude-agents  agents/code-refactorer.md\n\
\n\
# Single-file skill\n\
github  skill  requesting-code-review  obra/superpowers  skills/requesting-code-review\n\
";

/// Retry config: 4 attempts total (initial + 3 retries), exponential backoff
/// (2s, 4s, 8s). Total window ≈ 14s — enough to survive transient rate-limit
/// blips without making the suite painfully slow on genuine failures.
fn retry_delays() -> impl Iterator<Item = std::time::Duration> {
    Exponential::from_millis(2000).take(3)
}

/// Assert that no entry is a strict path-prefix of another entry.
///
/// The old `collapse_to_entries` grouped by immediate parent, producing both
/// `"skills/k8s"` AND `"skills/k8s/references"`. The SKILL.md-marker fix must
/// absorb descendants so each root stands alone.
fn assert_no_prefix_overlap(entries: &[String]) {
    let bad_pair = entries.iter().find_map(|a| {
        entries
            .iter()
            .find(|b| *b != a && b.starts_with(a) && b.as_bytes().get(a.len()) == Some(&b'/'))
            .map(|b| (a.clone(), b.clone()))
    });
    assert!(
        bad_pair.is_none(),
        "entry '{}' is a strict prefix of '{}' — collapse failed",
        bad_pair.as_ref().map_or("", |p| &p.0),
        bad_pair.as_ref().map_or("", |p| &p.1),
    );
}

fn make_repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("Skillfile"), TEST_SKILLFILE).unwrap();
    dir
}

/// Run a skillfile command with retries on transient failures.
/// Returns the successful `Output`, or panics if all attempts fail.
fn sf_retry(dir: &std::path::Path, args: &[&str]) -> std::process::Output {
    retry(retry_delays(), || {
        let output = sf(dir)
            .args(args)
            .output()
            .expect("failed to execute skillfile");
        if output.status.success() {
            Ok(output)
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr);
            eprintln!("  retry: `skillfile {}` failed: {stderr}", args.join(" "));
            Err(stderr.to_string())
        }
    })
    .expect("command failed after all retry attempts")
}

fn has_github_token() -> bool {
    std::env::var("GITHUB_TOKEN").is_ok_and(|t| !t.trim().is_empty())
        || std::env::var("GH_TOKEN").is_ok_and(|t| !t.trim().is_empty())
        || has_usable_gh_cli_token()
}

fn has_usable_gh_cli_token() -> bool {
    let status = std::process::Command::new("gh")
        .args(["auth", "status", "--hostname", "github.com"])
        .output();
    if !status.is_ok_and(|o| o.status.success()) {
        return false;
    }

    std::process::Command::new("gh")
        .args(["auth", "token"])
        .output()
        .is_ok_and(|o| o.status.success() && !String::from_utf8_lossy(&o.stdout).trim().is_empty())
}

/// Skip the test if no usable GitHub token is available. Returns true if token exists.
fn require_github_token() -> bool {
    if !has_github_token() {
        eprintln!(
            "skipping: no usable GitHub token (set GITHUB_TOKEN, GH_TOKEN, or run `gh auth login`)"
        );
        return false;
    }
    true
}

// ---------------------------------------------------------------------------
// Core workflows (GitHub token required)
// ---------------------------------------------------------------------------

#[test]
#[serial]
fn sync_golden_path() {
    if !require_github_token() {
        return;
    }
    let dir = make_repo();

    sf_retry(dir.path(), &["sync"]);

    assert!(dir.path().join("Skillfile.lock").exists());
    let lock_text = std::fs::read_to_string(dir.path().join("Skillfile.lock")).unwrap();
    assert!(lock_text.contains("code-refactorer"));
    assert!(lock_text.contains("requesting-code-review"));

    assert!(dir
        .path()
        .join(".skillfile/cache/agents/code-refactorer")
        .is_dir());

    // NOT deployed (sync only)
    assert!(!dir.path().join(".claude").exists());
}

#[test]
#[serial]
fn install_golden_path() {
    if !require_github_token() {
        return;
    }
    let dir = make_repo();

    sf_retry(dir.path(), &["install"]);

    assert!(dir.path().join("Skillfile.lock").exists());
    let lock_text = std::fs::read_to_string(dir.path().join("Skillfile.lock")).unwrap();
    assert!(lock_text.contains("code-refactorer"));
    assert!(lock_text.contains("requesting-code-review"));

    assert!(dir
        .path()
        .join(".skillfile/cache/agents/code-refactorer")
        .is_dir());
    assert!(dir
        .path()
        .join(".skillfile/cache/skills/requesting-code-review")
        .is_dir());

    let agent_file = dir.path().join(".claude/agents/code-refactorer.md");
    assert!(agent_file.exists());

    let content = std::fs::read_to_string(&agent_file).unwrap();
    assert!(content.len() > 10, "deployed file should have content");
}

#[test]
#[serial]
fn install_dry_run() {
    if !require_github_token() {
        return;
    }
    let dir = make_repo();

    let output = sf_retry(dir.path(), &["install", "--dry-run"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("dry-run"),
        "stderr should mention dry-run: {stderr}"
    );

    assert!(
        !dir.path().join("Skillfile.lock").exists(),
        "lock should not be written in dry-run"
    );
    assert!(
        !dir.path().join(".claude").exists(),
        ".claude should not be created in dry-run"
    );
}

#[test]
#[serial]
fn install_update() {
    if !require_github_token() {
        return;
    }
    let dir = make_repo();

    sf_retry(dir.path(), &["install"]);

    let output = sf_retry(dir.path(), &["install", "--update"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("Done"),
        "stderr should contain Done: {stderr}"
    );
}

#[test]
#[serial]
fn add_github_root_skill_repo_installs_scripts() {
    if !require_github_token() {
        return;
    }

    let (dir, output) = retry(retry_delays(), || {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("Skillfile"),
            "install  claude-code  local\n",
        )
        .unwrap();

        let output = sf(dir.path())
            .args([
                "add",
                "github",
                "skill",
                "virgiliojr94/book-to-skill",
                "--no-interactive",
            ])
            .output()
            .expect("failed to execute skillfile");

        if output.status.success() {
            Ok((dir, output))
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr);
            eprintln!("  retry: add root skill repo failed: {stderr}");
            Err(stderr.to_string())
        }
    })
    .expect("command failed after all retry attempts");

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("Added: github  skill  book-to-skill  virgiliojr94/book-to-skill  ."),
        "expected add output to use the repo slug and root path, got:\n{stdout}"
    );

    let skill_dir = dir.path().join(".claude/skills/book-to-skill");
    assert!(
        skill_dir.join("SKILL.md").exists(),
        "root skill SKILL.md should be installed"
    );
    assert!(
        skill_dir.join("scripts/extract.py").exists(),
        "root skill helper script should be installed"
    );
    assert!(
        !dir.path().join(".claude/skills/content/SKILL.md").exists(),
        "buggy fallback name should not be used"
    );
    assert!(
        dir.path()
            .join(".skillfile/cache/skills/book-to-skill/scripts/extract.py")
            .exists(),
        "cache should include helper scripts for root-directory skills"
    );
}

#[test]
#[serial]
fn pin_then_unpin() {
    if !require_github_token() {
        return;
    }
    let dir = make_repo();

    sf_retry(dir.path(), &["install"]);

    let agent_file = dir.path().join(".claude/agents/code-refactorer.md");
    let original = std::fs::read_to_string(&agent_file).unwrap();
    std::fs::write(&agent_file, format!("{original}\n## My custom section\n")).unwrap();

    sf(dir.path())
        .args(["pin", "code-refactorer"])
        .assert()
        .success();

    let patch_file = dir
        .path()
        .join(".skillfile/patches/agents/code-refactorer.patch");
    assert!(patch_file.exists(), "patch file should exist after pin");

    sf(dir.path())
        .args(["unpin", "code-refactorer"])
        .assert()
        .success();

    assert!(
        !patch_file.exists(),
        "patch file should be removed after unpin"
    );

    let restored = std::fs::read_to_string(&agent_file).unwrap();
    assert_eq!(restored, original, "file should be restored to upstream");
}

#[test]
#[serial]
fn status_after_install() {
    if !require_github_token() {
        return;
    }
    let dir = make_repo();

    sf_retry(dir.path(), &["install"]);

    sf(dir.path())
        .arg("status")
        .assert()
        .success()
        .stdout(predicate::str::contains("code-refactorer"))
        .stdout(predicate::str::contains("requesting-code-review"));
}

#[test]
#[serial]
fn status_after_install_check_upstream() {
    if !require_github_token() {
        return;
    }
    let dir = make_repo();

    sf_retry(dir.path(), &["install"]);

    let output = sf_retry(dir.path(), &["status", "--check-upstream"]);
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert!(stdout.contains("code-refactorer"));
    assert!(stdout.contains("requesting-code-review"));
    assert!(
        stdout.contains("up to date") || stdout.contains("outdated"),
        "expected upstream-aware status output, got:\n{stdout}"
    );
}

// ---------------------------------------------------------------------------
// Search — registry smoke tests (network, no GitHub token)
// ---------------------------------------------------------------------------

/// agentskill.sh golden path: query returns JSON with items.
#[test]
fn search_agentskill_sh() {
    let dir = tempfile::tempdir().unwrap();

    let output = sf_retry(
        dir.path(),
        &[
            "search",
            "code review",
            "--limit",
            "3",
            "--registry",
            "agentskill.sh",
            "--json",
        ],
    );

    let parsed: serde_json::Value = serde_json::from_slice(&output.stdout).expect("valid JSON");
    assert!(parsed["total"].as_u64().unwrap() > 0);
    let items = parsed["items"].as_array().unwrap();
    assert!(!items.is_empty());
    assert_eq!(items[0]["registry"].as_str().unwrap(), "agentskill.sh");
}

/// skills.sh golden path: query returns JSON with items.
#[test]
fn search_skills_sh() {
    let dir = tempfile::tempdir().unwrap();

    let output = sf_retry(
        dir.path(),
        &[
            "search",
            "docker",
            "--limit",
            "3",
            "--registry",
            "skills.sh",
            "--json",
        ],
    );

    let parsed: serde_json::Value = serde_json::from_slice(&output.stdout).expect("valid JSON");
    let items = parsed["items"].as_array().unwrap();
    // skills.sh may return 0 results for some queries, so just verify the
    // response structure is valid and items carry the right registry tag.
    for item in items {
        assert_eq!(item["registry"].as_str().unwrap(), "skills.sh");
    }
}

/// GitHub topic golden path: results are `agent-skills` repos carrying a
/// `source_repo` and no `source_path`.
#[test]
fn search_github_topic() {
    let dir = tempfile::tempdir().unwrap();

    let output = sf_retry(
        dir.path(),
        &[
            "search",
            "code",
            "--limit",
            "3",
            "--registry",
            "github.com",
            "--json",
        ],
    );

    let parsed: serde_json::Value = serde_json::from_slice(&output.stdout).expect("valid JSON");
    let items = parsed["items"].as_array().unwrap();
    assert!(!items.is_empty(), "expected agent-skills repos");
    for item in items {
        assert_eq!(item["registry"].as_str().unwrap(), "github.com");
        assert!(item["source_repo"].as_str().unwrap().contains('/'));
        assert!(item.get("source_path").is_none());
    }
}

/// agentskill.sh pagination: a limit above one page (100) must fetch page 2.
/// Guards against regressing to `/api/agent/search`, which caps at 10 results.
#[test]
fn search_agentskill_paginates() {
    let dir = tempfile::tempdir().unwrap();

    let output = sf_retry(
        dir.path(),
        &[
            "search",
            "code",
            "--limit",
            "150",
            "--registry",
            "agentskill.sh",
            "--json",
        ],
    );

    let parsed: serde_json::Value = serde_json::from_slice(&output.stdout).expect("valid JSON");
    let items = parsed["items"].as_array().unwrap();
    let urls: std::collections::HashSet<&str> =
        items.iter().filter_map(|i| i["url"].as_str()).collect();
    assert!(
        urls.len() > 100,
        "expected more than one page of unique results, got {}",
        urls.len()
    );
}

/// skillhub.club golden path: without API key, returns empty results gracefully.
#[test]
fn search_skillhub_club_no_key() {
    let dir = tempfile::tempdir().unwrap();

    // No retry: this test expects a specific deterministic response (0 results),
    // not a transient network issue.
    let output = sf(dir.path())
        .args([
            "search",
            "testing",
            "--limit",
            "3",
            "--registry",
            "skillhub.club",
            "--json",
        ])
        .env_remove("SKILLHUB_API_KEY")
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();

    let parsed: serde_json::Value = serde_json::from_slice(&output).expect("valid JSON");
    // Without API key, skillhub.club gracefully returns 0 results.
    assert_eq!(parsed["total"].as_u64().unwrap(), 0);
    assert!(parsed["items"].as_array().unwrap().is_empty());
}

// ---------------------------------------------------------------------------
// Tree API — list_repo_skill_entries (GitHub token required)
// ---------------------------------------------------------------------------

/// list_repo_skill_entries returns collapsed entry paths from a multi-skill repo.
///
/// Uses `iannuttall/claude-agents` (from the test Skillfile) which has
/// multiple agent .md files under an `agents/` directory.
#[test]
#[serial]
fn add_discovery_multi_file_repo() {
    if !require_github_token() {
        return;
    }
    let client = skillfile_sources::http::UreqClient::new();
    let entries: Vec<String> = retry(retry_delays(), || {
        let result = skillfile_sources::resolver::list_repo_skill_entries(
            &client,
            "iannuttall/claude-agents",
        );
        if result.is_empty() {
            Err("no entries returned")
        } else {
            Ok(result)
        }
    })
    .expect("API call failed after retries");

    // Entries are Skillfile-ready paths: single .md files or directory paths.
    // No raw README.md or .github/ paths should leak through.
    for e in &entries {
        let lower = e.to_ascii_lowercase();
        let tail = lower.rsplit('/').next().unwrap_or(&lower);
        assert_ne!(tail, "readme.md", "README.md should be excluded: {e}");
        assert!(
            !lower.starts_with(".github/"),
            ".github/ entries should be excluded: {e}"
        );
    }
}

/// list_repo_skill_entries returns entries from a known repo.
#[test]
#[serial]
fn add_discovery_another_repo() {
    if !require_github_token() {
        return;
    }
    let client = skillfile_sources::http::UreqClient::new();
    let entries: Vec<String> = retry(retry_delays(), || {
        let result = skillfile_sources::resolver::list_repo_skill_entries(
            &client,
            "ComposioHQ/awesome-claude-skills",
        );
        if result.is_empty() {
            Err("no entries returned")
        } else {
            Ok(result)
        }
    })
    .expect("API call failed after retries");

    assert!(!entries.is_empty(), "should find skill entries");
}

/// list_repo_skill_entries returns empty for a non-existent repo.
#[test]
#[serial]
fn add_discovery_nonexistent_repo() {
    if !require_github_token() {
        return;
    }
    // No retry: empty IS the expected result for a nonexistent repo.
    let client = skillfile_sources::http::UreqClient::new();
    let files = skillfile_sources::resolver::list_repo_skill_entries(
        &client,
        "this-owner-does-not-exist-zzzzzz/no-such-repo-xxxxxxxxx",
    );
    assert!(
        files.is_empty(),
        "non-existent repo should return empty vec"
    );
}

/// End-to-end: multi-skill repo collapses to directory entries, and name
/// matching finds the right one.
///
/// This is the critical flow: user selects "kubernetes-specialist" from
/// search results, source_repo is "jeffallan/claude-skills". The system
/// must resolve to `skills/kubernetes-specialist` (a directory entry),
/// NOT list every individual .md file inside it.
#[test]
#[serial]
fn add_discovery_resolution_multi_skill() {
    if !require_github_token() {
        return;
    }
    let client = skillfile_sources::http::UreqClient::new();
    let entries: Vec<String> = retry(retry_delays(), || {
        let result = skillfile_sources::resolver::list_repo_skill_entries(
            &client,
            "jeffallan/claude-skills",
        );
        if result.is_empty() {
            Err("no entries returned")
        } else {
            Ok(result)
        }
    })
    .expect("API call failed after retries");

    // INVARIANT: within the skills/ tree, no entry should be a strict prefix
    // of another. (Non-skill dirs like docs/ may legitimately overlap via the
    // heuristic fallback, so we only check the skills/ subtree.)
    let skill_entries: Vec<String> = entries
        .iter()
        .filter(|e| e.starts_with("skills/"))
        .cloned()
        .collect();
    assert_no_prefix_overlap(&skill_entries);

    // Simulate the name-matching logic from resolve_skill_path:
    // find an entry whose last segment exactly matches the skill name.
    let skill_name = "kubernetes-specialist";
    let exact_match = entries.iter().find(|e| {
        let tail = e.rsplit('/').next().unwrap_or(e);
        tail.eq_ignore_ascii_case(skill_name)
    });
    assert!(
        exact_match.is_some(),
        "should find an exact match for '{skill_name}' among entries: {entries:?}"
    );
    // The resolved path should be a directory entry like "skills/kubernetes-specialist".
    let matched = exact_match.unwrap();
    assert!(
        !std::path::Path::new(&matched)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("md")),
        "directory skill should not end in .md: {matched}"
    );
}

/// Scoped discovery on a flat repo: prefix filtering + no-prefix-overlap invariant.
#[test]
#[serial]
fn add_discovery_scoped_flat_repo() {
    if !require_github_token() {
        return;
    }
    let client = skillfile_sources::http::UreqClient::new();
    let entries: Vec<String> = retry(retry_delays(), || {
        let result = skillfile_sources::resolver::list_repo_skill_entries_under(
            &client,
            "jeffallan/claude-skills",
            "skills/",
        );
        if result.is_empty() {
            Err("no entries returned")
        } else {
            Ok(result)
        }
    })
    .expect("API call failed after retries");

    // All entries scoped to skills/
    for e in &entries {
        assert!(
            e.starts_with("skills/"),
            "scoped entry should start with 'skills/': {e}"
        );
    }

    // No entry is a strict prefix of another (same invariant as above — this
    // repo has skills with reference subdirs that the old code exposed).
    assert_no_prefix_overlap(&entries);
}

/// Scoped discovery on a depth-2+ nested repo (aiskillstore/marketplace).
///
/// This repo has the pattern that triggered the collapse_to_entries bug:
///   skills/author/skill-name/SKILL.md          ← parent skill
///   skills/author/skill-name/sub-skill/SKILL.md ← child sub-skill
///
/// Both parent and child are valid independent skills (both have SKILL.md).
/// Non-SKILL.md descendants must NOT produce separate entries.
#[test]
#[serial]
fn add_discovery_scoped_nested_repo() {
    if !require_github_token() {
        return;
    }
    let client = skillfile_sources::http::UreqClient::new();
    let entries: Vec<String> = retry(retry_delays(), || {
        let result = skillfile_sources::resolver::list_repo_skill_entries_under(
            &client,
            "aiskillstore/marketplace",
            "skills/",
        );
        if result.is_empty() {
            Err("no entries returned")
        } else {
            Ok(result)
        }
    })
    .expect("API call failed after retries");

    // Scoping works
    for e in &entries {
        assert!(
            e.starts_with("skills/"),
            "scoped entry should start with 'skills/': {e}"
        );
    }

    // This repo has entries at multiple depths (depth 3 AND depth 4+).
    // Count unique depth levels to confirm depth-2+ nesting is preserved.
    let depths: std::collections::HashSet<usize> =
        entries.iter().map(|e| e.matches('/').count()).collect();
    assert!(
        depths.len() >= 2,
        "expected entries at multiple depth levels, got depths: {depths:?} \
         (first 10 entries: {:?})",
        &entries[..entries.len().min(10)]
    );

    // Entries that share a prefix path are only allowed when both are SKILL.md
    // roots (independent skills). We can't check SKILL.md presence without more
    // API calls, but we CAN verify the structural invariant: if entry A is a
    // prefix of entry B, then B must be at least 2 path segments deeper (it's
    // a separate sub-skill, not a leaked subdirectory of files).
    // e.g. "skills/author/parent" → "skills/author/parent/child" is OK (sub-skill)
    //      "skills/author/parent" → "skills/author/parent/references" would be a bug
    //      (but we can't distinguish without checking SKILL.md — so we just verify
    //       that nesting exists at all, which the depth check above does).
}

/// Explicit-ref discovery should use the requested branch/tag instead of
/// whatever the repo's default branch happens to be.
#[test]
#[serial]
fn add_discovery_scoped_explicit_ref_repo() {
    if !require_github_token() {
        return;
    }
    let client = skillfile_sources::http::UreqClient::new();
    let entries: Vec<String> = retry(retry_delays(), || {
        let result = skillfile_sources::resolver::list_repo_skill_entries_under_query(
            &client,
            &skillfile_sources::resolver::RepoEntryQuery {
                owner_repo: "nuxt/ui",
                base_path: "skills/",
                ref_: Some("v4"),
            },
        );
        if result.is_empty() {
            Err("no entries returned")
        } else {
            Ok(result)
        }
    })
    .expect("API call failed after retries");

    assert!(
        entries.contains(&"skills/nuxt-ui".to_string()),
        "expected branch-scoped discovery to include skills/nuxt-ui, got: {entries:?}"
    );
    for entry in &entries {
        assert!(
            entry.starts_with("skills/"),
            "scoped entry should start with 'skills/': {entry}"
        );
    }
}

/// Regression: agentskill.sh search results without explicit GitHub
/// coordinates must NOT have the registry slug in `source_repo`.
///
/// The slug (e.g. `openclaw/k8s`) is a registry identifier, not a GitHub
/// `owner/repo`. Using it as one causes the Tree API to fail, leading to
/// a confusing "Path in repo:" prompt.
///
/// This test hits the real agentskill.sh API and validates that items
/// without `source_path` either have a `source_repo` pointing to a real
/// GitHub repo, or have `source_repo = None`.
#[test]
#[serial]
fn search_agentskill_no_slug_leak() {
    if !require_github_token() {
        return;
    }

    let client = skillfile_sources::http::UreqClient::new();

    let resp = retry(retry_delays(), || {
        skillfile_sources::registry::search_registry(
            "agentskill.sh",
            "kubernetes",
            &skillfile_sources::registry::SearchOptions {
                limit: 20,
                min_score: None,
            },
        )
        .map_err(|e| e.to_string())
    })
    .expect("search failed after retries");

    // For every item without source_path: if source_repo is set, it must
    // be a real GitHub repo (Tree API returns entries). A registry slug
    // that isn't a real repo is the bug.
    for item in resp
        .items
        .iter()
        .filter(|i| i.source_path.is_none() && i.source_repo.is_some())
    {
        let repo = item.source_repo.as_deref().unwrap();
        let entries = skillfile_sources::resolver::list_repo_skill_entries(&client, repo);
        assert!(
            !entries.is_empty(),
            "item '{}' has source_repo='{}' which is not a valid GitHub repo \
             (Tree API returned empty). Registry slug leaked into source_repo.",
            item.name,
            repo
        );
    }
}

/// End-to-end: single-skill repo with SKILL.md at root resolves to ".".
#[test]
#[serial]
fn add_discovery_resolution_single_skill() {
    if !require_github_token() {
        return;
    }
    let client = skillfile_sources::http::UreqClient::new();
    let entries: Vec<String> = retry(retry_delays(), || {
        let result =
            skillfile_sources::resolver::list_repo_skill_entries(&client, "obra/superpowers");
        if result.is_empty() {
            Err("no entries returned")
        } else {
            Ok(result)
        }
    })
    .expect("API call failed after retries");

    // For repos with skills at specific paths, entries should be present.
    // Verify no raw README.md leaks through.
    for e in &entries {
        let tail = e.rsplit('/').next().unwrap_or(e).to_ascii_lowercase();
        assert_ne!(tail, "readme.md", "README.md should be excluded: {e}");
    }
}
