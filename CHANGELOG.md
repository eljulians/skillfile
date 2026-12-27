# Changelog

All notable changes to skillfile are documented here.

---

## Unreleased

### Fixed

- **Deleting a Skillfile line no longer leaves an orphaned lock entry** - `skillfile install` and `skillfile sync` now remove lock entries that are no longer in the Skillfile, along with cache directories no other entry uses, so `skillfile validate` passes again without editing `Skillfile.lock` by hand. Nothing is removed while the Skillfile has lines that cannot be parsed by @ychampion

## v1.10.0 - 27-11-2026

### Added

- **Search loads more results as you scroll** - the `skillfile search` TUI is no longer capped at 20 results, and `PgUp`/`PgDn` move a screen at a time.

### Changed

- **`--limit` applies to scripted search output** - `--json` and `--no-interactive` still default to 20 results, but `--limit` (1-1000) now fetches as many pages as needed. In the TUI, `--limit` is an optional cap instead of a default of 20.
- **Search JSON includes `has_more`** - `skillfile search --json` output adds a `has_more` field indicating that more results exist beyond `items`.
- **Security audits are fetched for visible rows only** - the search TUI no longer starts an audit request for every skills.sh result at once.
- **Dependency refresh** - bumped `toml` to 1.2.1, `similar` to 3.2.1, and `cliclack` to 0.5.6.

### Fixed

- **agentskill.sh searches return more than 10 results** - search now uses agentskill.sh's paginated skills API instead of an endpoint that silently returned at most 10 results whatever the requested limit. Results also carry GitHub coordinates more often, so adding them needs fewer extra lookups.
- **Bulk add failures return a nonzero exit status** - selected entries continue processing, duplicates remain skips, and the summary reports failures separately by @Boulea7
- **Entries no install target can deploy are reported** - `skillfile install` and `skillfile validate` now warn when no configured install target supports an entry's entity type (such as an `agent` entry with only skills-only platforms), instead of reporting success while the entry is installed nowhere by @costajohnt
- **Stalled network requests no longer hang commands** - HTTP requests now time out after 10 seconds connecting, 30 seconds waiting for a response, or 60 seconds receiving the response body, instead of blocking `install`, `add`, or `search` indefinitely by @luantaraschi
- **An invalid `config.toml` is no longer overwritten** - saving a token or personal install targets now fails and leaves an unreadable or unparseable file untouched, instead of replacing it and dropping its existing settings by @SAY-5

## v1.9.3 - 21-11-2026

### Changed

- **Dependency refresh** - bumped `clap` to 4.6.6.

### Fixed

- **`--dry-run` no longer downloads locked entries** - `install --dry-run` and `sync --dry-run` now report that a locked entry would be re-fetched instead of downloading it and rewriting `.skillfile/cache/` by @luantaraschi
- **`skillfile status` checks GitLab upstreams** - locked GitLab entries are now compared against their upstream instead of always showing as `locked`, and `url` entries report `upstream n/a` since they have no upstream ref by @luantaraschi
- **`skillfile add github ... --name` is honoured during discovery** - the custom name is now applied when discovery resolves to a single entry instead of being silently dropped, and a discovery that matches several entries is rejected with a clear message by @luantaraschi
- **Invalid entry names and empty refs are caught while parsing** - entry names made only of dots (such as `.` or `..`) and GitHub repos written as `owner/repo@` with nothing after `@` are now skipped with a warning instead of causing confusing errors later by @Sarthak-Shreshtha01
- **Unknown install platforms are skipped instead of failing** - `skillfile install --update`, `skillfile info`, and `skillfile status` now ignore install targets for platforms they do not recognize rather than aborting by @mayuriphad
- **Missing GitLab directories now fail explicitly** - a 404 from the GitLab tree API is reported as an error instead of being treated as an empty directory by @SAY-5
- **`rustls` updated for RUSTSEC-2026-0285** - bumped `rustls` to 0.23.46 and `rustls-webpki` to 0.103.17 by @Boulea7

## v1.9.2 - 31-08-2026

### Changed

- **Rust 1.88 is required for source builds** - `cargo install --locked skillfile` and other source builds now require Rust 1.88 or newer; prebuilt installs are unaffected.
- **Dependency refresh** - bumped `ureq` to 3.4.0, `thiserror` to 2.0.20, `similar` to 3.1.2, `clap_complete` to 4.6.9, `html-escape` to 0.2.15, `shlex` to 2.0.1, `toml` to 1.1.4, `ratatui` to 0.30.2, and `serial_test` to 3.5.0.

### Fixed

- **Re-running `skillfile init` preserves tab-separated install lines** - existing platform configuration is now recognized when entries use tabs between fields by @vjymisal0
- **`skillfile add` preserves entries without a trailing newline** - adding an entry no longer merges with the final existing entry in a newline-free `Skillfile` by @alloutflo
- **Registry searches handle special characters** - search queries containing characters such as spaces are encoded correctly before being sent to registries by @luantaraschi
- **Failed registry searches now report an error** - `skillfile search` no longer presents an empty result as success when every configured registry fails by @luantaraschi

## v1.9.1 - 27-07-2026

### Changed

- **Dependency refresh** - bumped `serde` to 1.0.229.

### Fixed

- **Failed update checks are cached briefly** - slow or unavailable GitHub release checks no longer add the full wait to every command, while successful checks remain cached for 24 hours by @ychampion
- **Unresolved conflicts now fail `skillfile resolve`** - leaving conflict markers in the editor returns a nonzero exit instead of allowing scripts to continue as though resolution succeeded by @ychampion
- **Install warnings are printed once** - `skillfile install` no longer repeats manifest warnings that it has already displayed by @Rehan30g
- **Stale patches are reported explicitly** - `skillfile status` and `skillfile info` no longer describe an entry as clean when its saved patch cannot apply, including when an upstream change removes the patched file or changes its cache layout, by @ychampion

## v1.9.0 - 21-07-2026

### Added

- **Custom install paths** - deploy skills and agents to any filesystem directory with `install-path`, including AI tools without a built-in target by @mto-s

### Changed

- **Dependency refresh** - bumped `serde_json` to 1.0.151 and `thiserror` to 2.0.19.

### Fixed

- **Boolean environment flags now require explicit true values** - `CI=false` no longer blocks `skillfile init`, while `SKILLFILE_QUIET=0` and `SKILLFILE_NO_UPDATE_NOTIFIER=0` no longer enable their respective flags by @floze-the-genius

## v1.8.0 - 17-07-2026

### Added

- **`skillfile list` command** - inspect declared skills, agents, source details, and install targets without reading lock/cache state or making network calls; filter by entity type, print names only, or emit JSON for scripts by @ebbsanchez and @clancyclaw

### Fixed

- **Interactive add now rejects piped input instead of hanging** - bare `skillfile add` and bulk selection require stdin as well as stderr to be attached to a terminal before starting their interactive UI by @ychampion
- **Formatting keeps quoted manifest fields valid** - `skillfile add` and `skillfile format` now preserve paths and other fields containing whitespace or `#` instead of rewriting them into a different entry by @ychampion
- **Pinned files now keep stable modification status across line-ending styles** - patch round-trips preserve a missing final newline, and CRLF/LF differences no longer make a freshly pinned file appear modified by @ychampion

## v1.7.4 - 13-07-2026

### Changed

- **Dependency refresh** - bumped `clap_complete` to 4.6.7.

### Fixed

- **Directory-entry keys now stay consistent during updates and patch application** - `skillfile install --update` preserves edits to nested files when cache paths use platform-native separators, and directory patches use the same portable keys as installed file maps by @ychampion
- **GitHub single-file fetches now handle encoded paths correctly** - GitHub entries that point directly at files with spaces, `#`, or non-ASCII characters in their path now fetch the intended raw file instead of failing with an invalid URI error or requesting the wrong path by @humammoin09-blip

## v1.7.3 - 10-07-2026

### Fixed

- **Search-to-add now reports GitHub discovery failures** - rate-limit, authentication, network, and malformed-response errors are shown instead of being silently converted into an empty result and a misleading `Path in repo:` prompt by @ychampion
- **Root skill discovery now accepts lowercase marker files** - repositories that use `skill.md` at the root are now fetched as complete root skills instead of falling back to an empty or incomplete directory payload by @w3lld1
- **Directory cache keys are normalized across platforms** - `skillfile status`, `skillfile pin`, and `skillfile diff` now compare nested directory-entry files with forward-slash keys even when the local platform reports Windows-style separators, so changed nested files are not silently skipped on Windows by @w3lld1
- **`GITLAB_HOST` is now normalized before use** - a value written with a scheme (`https://gitlab.example.com`, the format glab's own docs use) no longer produces a broken double-scheme URL, and a trailing slash (`gitlab.example.com/`) no longer silently drops the auth token by breaking host matching. The scheme prefix and trailing slashes are stripped, so `https://gitlab.example.com/` and `gitlab.example.com` behave identically by @Rehan30g

## v1.7.2 - 08-07-2026

### Fixed

- **`skillfile install` now keeps deploying healthy entries even when another upstream entry fails** - sync preserves successful SHA resolutions, cache fetches, and lock updates, then installs the valid cached entries before returning the upstream error instead of stopping the whole run early.
- **Incomplete directory caches are no longer treated as valid installs** - staged cache replacement now publishes remote directory updates only after content and metadata are complete, which prevents metadata-only or partially written caches from being deployed as if they were healthy.
- **Missing upstream directories now fail explicitly instead of looking like empty content** - GitHub and GitLab directory fetches now surface invalid or missing manifest paths as errors, rather than accepting an empty result and exiting successfully.
- **Existing installed skill directories now pick up newly added upstream files without overwriting local edits** - nested installs fill in missing files such as helper scripts while leaving already edited files in place.
- **Directory deployment is hardened against symlink traversal** - source and destination symlinks are now rejected across fresh installs, overwrite installs, and merge-style installs.

### Changed

- **Dependency refresh** - bumped `console` to 0.16.4, `similar` to 3.1.1, `insta` to 1.48.0, and `serial_test` to 3.5.0.

## v1.7.1 - 02-06-2026

### Fixed

- **Root repo skills now keep helper files and use the repo name when added from `.`** - adding a skill from the repository root now installs the full root payload, including helper files like `scripts/extract.py`, instead of falling back to a single `SKILL.md` install.

## v1.7.0 - 01-06-2026

### Added

- **GitLab support** by @jamisonbryant

### Changed

- Bumped `serde_json` to 1.0.150.

## v1.6.4 - 26-05-2026

### Added

- **Inline GitHub refs for GitHub entries** - you can now use `owner/repo@ref` in both `skillfile add github` and committed `Skillfile` entries to target a specific branch, tag, or commit SHA without splitting the ref into a separate field. When both forms are present, the inline `@ref` takes priority by @kuainx

### Changed

- **GitHub discovery is more flexible on nonstandard default branches** - when a repo does not use `main` or `master`, skillfile now falls back to the repo's actual `default_branch` for discovery and SHA resolution. This makes repos that default to names like `v4` or `develop` work without extra manual input by @kuainx
- **Dependency refresh** - bumped `rexpect` to 0.7.1.

## v1.6.3 - 21-05-2026

### Changed

- **`skillfile add` is easier to scan and filter in the TUI** - directory entries now show a folder icon before the label, the idle status bar explicitly advertises `type to filter`, and active filtering keeps `Enter` / `Esc` guidance visible with `Esc` relabeled to `clear` by @niklasmarderx
- **Dependency refresh** - bumped `clap_complete` to 4.6.5 and `assert_cmd` to 2.2.2.

## v1.6.2 - 11-05-2026

### Fixed

- **`skillfile search` now auto-resolves renamed and hyphenated skill paths more reliably** - choosing a result like `linkedin profile optimizer` from `skills.sh` now correctly maps the display name to the upstream repo path `skills/linkedin-profile-optimizer` instead of dropping into the manual `Path in repo:` prompt.
- **Search-to-add is more resilient when local GitHub auth is broken** - GitHub path discovery now retries public GitHub requests without auth after `401` or auth-masked `404` responses, so an invalid cached `gh` token no longer breaks adding public skills from search results.

## v1.6.1 - 05-05-2026

### Fixed

- **Zsh autocomplete now works reliably** - `skillfile completions zsh` now generates a dynamic completion hook that calls back into `skillfile` at completion time, so commands like `info`, `remove`, `pin`, `unpin`, `diff`, and `resolve` can complete entry names from your `Skillfile`.
- **Zsh setup guidance is clearer** - the recommended setup now uses `source <(skillfile completions zsh)` to avoid stale `compinit` / `.zcompdump` state after upgrades, with a documented fallback for file-based setups.

## v1.6.0 - 04-05-2026

### Added

- **`skillfile info <name>`** - inspect a single skill or agent with its source, ref, lock SHA, pin status, install locations, cache path, and local modification state by @costajohnt
- **Junie adapter** - skillfile can now deploy skills and agents to Junie by @RLittlesII

### Changed

- **Clearer `skillfile add` outcome summary** - `add` now reports which targets were updated and which were skipped after the command completes. By @niklasmarderx
- **Styled `status` and `validate` output** - terminal output now uses color while captured output stays plain text for scripts and tests. By @niklasmarderx
- **`skillfile add` now respects personal platform config** - when a shared repo omits `install` lines, `add` now installs to targets from personal config.
- **Dependency refresh** - bumped `clap` to 4.6.1, `clap_complete` to 4.6.2, and `assert_cmd` to 2.2.1.

### Security

- **`rustls-webpki` updated to 0.103.13** - pulls in the fix for `RUSTSEC-2026-0104` by @niklasmarderx

### Fixed

- **Multi-target auto-pin no longer trusts the first install target** - `skillfile install --update` now compares every configured install target before saving local edits. Matching edits on secondary targets are preserved, and divergent edits now stop with an explicit error instead of risking silent data loss.
- **Pinned drift detection is now patch-aware** - `skillfile status` and `skillfile info` now compare installed content against the cached upstream plus the saved patch, so extra unsaved edits are shown as modified instead of being hidden by the mere presence of a pin.
- **Missing remote installs are now visible** - locked remote entries now show `[not installed]` or `[partial install]` in `status`, and `info` marks missing install locations explicitly.
- **Rollback paths are more reliable** - failed installs and blocked target paths now clean up partial writes more consistently across `add` and `install`.

## v1.5.0 - 12-04-2026

### Added

- **Google Antigravity adapter** - skillfile can now deploy skills to Antigravity. Local installs go to `.agents/skills/`; global installs go to `~/.gemini/antigravity/skills`.

### Changed

- **Skills now deploy in a normalized directory layout across platforms** - single-file skills are now installed as `<platform>/skills/<name>/SKILL.md` instead of flat `<name>.md` files. This makes skill layouts consistent with directory-based skills and better matches how platforms like Claude Code and Copilot load skills.
- **Automatic migration from legacy flat skill files** - re-running `skillfile install` now cleans up orphaned legacy `<name>.md` skill files after deploying the normalized directory layout, preventing duplicate skill loading after upgrades.
- **`skillfile status` now prints a summary block** - the command now ends with totals for skills and agents, plus pinned/modified counts and the active install targets, making larger Skillfiles easier to scan.
- **Pre-commit formatting hook included** - the repo now ships a `.pre-commit-config.yaml` that runs `cargo fmt --all` before commit, reducing formatting churn in PRs.

### Fixed

- **Local drift detection now checks every install target** - `status` no longer misses modified skills or agents just because the first configured install target happens to be unchanged. This also fixes patch-aware comparisons for normalized nested skill installs.

## v1.4.2 - 31-03-2026

### Security

- **GitHub tokens no longer sent to third-party registries** - `build_get` and `build_post` unconditionally attached `Authorization: Bearer` headers to every HTTP request, sending GitHub tokens to agentskill.sh, skills.sh, and skillhub.club. Tokens are now wrapped in an opaque `GithubToken` newtype whose only extraction method gates on an exact-host allowlist (`api.github.com`, `raw.githubusercontent.com`). The inner field is private with no `Debug`/`Clone`/`Deref`, making accidental leakage structurally impossible.

### Changed

- **Dependencies updated** - bumped `console` (0.16.3), `cliclack` (0.5.2), `crossterm` (0.29.0), `insta` (1.47.1), and `assert_cmd` (2.2.0).
- **CI reliability** - upstream GitHub API tests now run sequentially with exponential backoff, eliminating rate-limit flakes on PRs.

---

## v1.4.1 - 23-03-2026

### Fixed

- **`cargo install` binary bloat** - `cargo install skillfile` produced a 7.9 MB binary (nearly double the GitHub Release binary) because workspace-level `[profile.release]` settings are not included in published crates. Added the release profile directly to the CLI crate's `Cargo.toml` so all install methods now produce the same ~4 MB optimized binary with LTO and strip enabled.

---

## v1.4.0 - 23-03-2026

### Added

- **One-line installer** - `curl -fsSL .../install.sh | sh` detects OS and architecture, downloads the right binary to `~/.local/bin/`, and prints a PATH hint if needed. Supports `SKILLFILE_VERSION` and `SKILLFILE_INSTALL_DIR` overrides. Served as a release asset so it never reflects in-progress work on master.
- **`cargo-binstall` support** - `cargo binstall skillfile` now downloads the pre-built binary in seconds instead of compiling from source. Zero config needed, piggybacks on existing release assets.
- **Windows support** - pre-built `x86_64-pc-windows-msvc` binary in releases. Path separators normalized to forward slashes in deploy keys. CRLF line endings handled in patch application. Windows CI test job added.
- **Local path drift in status** - `skillfile status` now shows `✗ path missing: <path>` for local entries whose file or directory no longer exists on disk. Previously all local entries showed `local` regardless of path validity.
- **GitHub token config + init wizard** - `skillfile init` now walks you through GitHub token setup after platform selection. Detects existing tokens from env vars, `gh` CLI, or config file. Offers paste-and-validate or skip. Token is saved to `~/.config/skillfile/config.toml` with `0o600` permissions. The token discovery chain now checks: `GITHUB_TOKEN` env → `GH_TOKEN` env → config file → `gh auth token`.
- **SKILL.md preview in search TUI** - the search TUI preview pane now shows rendered SKILL.md content. Each registry fetches content through its own strategy: agentskill.sh extracts from Nuxt hydration data, skills.sh tries raw GitHub URLs with page-scrape fallback. Frontmatter fields (name, description, risk, source) render as a metadata header above the body.

### Changed

- **HTML entity decoding** - replaced hand-rolled 8-entity decoder with the `html-escape` crate, covering all 2,231+ named, numeric, and hex HTML entities. Fixes garbled characters in skills.sh preview content.
- **Shell completions** - `skillfile completions <shell>` generates static completion scripts for bash, zsh, fish, and PowerShell. Dynamic completions via `eval "$(COMPLETE=bash skillfile)"` add entry name completion for `remove`, `pin`, `unpin`, `diff`, and `resolve` by reading the Skillfile at tab-press time.

### Fixed

- **Update notice missing on remaining commands** - clap's `parse()` called `process::exit(0)` internally, bypassing the update notification at the end of `main()`. Replaced with `try_parse()` so that the update notice always prints.
- **Search-to-add broken for agentskill.sh monorepo entries** - registry slugs (e.g. `openclaw/k8s-config-gen`) were leaking into `source_repo` and being treated as GitHub `owner/repo` values. The Tree API would fail, leading to a confusing "Path in repo:" prompt. Now `source_repo` is only set when real GitHub coordinates exist.
- **Coordinate resolution for agentskill.sh skills** - when the detail API can't find a skill by name (common for large registries), the system now scrapes the skill page HTML for GitHub coordinates as a fallback. Resolves repo and path without user intervention.
- **Directory sync fails silently on massive repos** - `list_github_dir_recursive` used the recursive Tree API which truncates at ~7000 entries. Skills deep in the alphabet (e.g. `skills/ivangdavila/k8s` in `openclaw/skills`) would silently get zero content. Now falls back to the GitHub Contents API for the specific directory when the tree returns empty.

---

## v1.3.0 - 18-03-2026

### Added

- **Interactive add wizard** - `skillfile add` with no subcommand launches a guided wizard. Pick a source (GitHub, search, local, URL), answer a few prompts, and skills get added and installed. Zero CLI syntax to memorize.
- **Split-pane TUI for bulk add** - discovering skills from a GitHub repo now opens a full-screen split-pane browser matching the `search` experience. Left pane: multi-select list with checkboxes. Right pane: live SKILL.md preview with name, description, risk level, source, GitHub URL, and the first 20 lines of body content. Filter by typing, toggle all with `a`, scroll preview with Tab/Shift+Tab.
- **Bulk add from any GitHub repo** - `skillfile add github skill owner/repo` discovers every skill in the repo via the Tree API. Works with repos of any depth, including author-namespaced structures. Each selected entry becomes an independent Skillfile line.
- **Factory (Droid) platform adapter** - 8th supported platform. Skills deploy to `.factory/skills/` (nested), agents to `.factory/droids/` (flat).
- **Repo validation** - both the wizard and the explicit CLI validate that the GitHub repo exists before attempting Tree API discovery. Typos now produce "repository not found" instead of the misleading "no skills found."
- **Path hints in wizard** - after entering a repo, the wizard scans for top-level directories and shows them as hints (e.g. "found: skills, agents (or . for all)").
- **6 new clippy restriction lints** at deny level: `empty_structs_with_brackets`, `rest_pat_in_fully_bound_structs`, `format_push_string`, `needless_raw_strings`, `verbose_file_reads`, `string_lit_chars_any`. Plus 2 new `clippy.toml` thresholds: `too-large-for-stack = 512`, `enum-variant-size-threshold = 256`.
- **Fuzzer upgraded** - 7 semantic invariants (up from crash-freedom only): name validity, source field non-empty, `owner_repo` contains `/`, install targets, warnings, idempotency, unique names. Fuzz job moved from daily schedule to PR CI pipeline.

### Changed

- **`path` is now optional in `skillfile add github`** - omitting the path defaults to full-repo discovery (`.`). No more clap error when you forget the path argument.
- **Single-entry discovery skips the TUI** - when exactly one entry is found, it's added directly without opening the multi-select browser.
- **Skill boundary detection rewritten** - `collapse_to_entries()` now uses SKILL.md markers to detect skill roots at any depth. A directory containing `SKILL.md` claims all descendant files. Directories without markers fall back to the immediate-parent heuristic.
- **Parser validates `owner_repo` format** - `parse_github_entry` now rejects `owner_repo` values without `/` in the explicit-name branch. Found by the fuzzer.
- **Non-ASCII path support** - file paths with Unicode characters (Chinese filenames, spaces) are now percent-encoded for `raw.githubusercontent.com` fetches.
- **README revamped** - new Quick Start showing the wizard, updated examples to use `anthropics/courses`, new "Team workflow" section documenting in-house skills + community skills committed together.

### Fixed

- **`is_discovery_path()` case sensitivity** - used `ends_with(".md")` instead of `Path::extension()` with case-insensitive comparison.
- **Invalid URL for root path entries** - `build_github_url` generated `/blob/{ref_}/.` for root path `"."` instead of `/tree/{ref_}`.
- **Render loop allocation** - `draw_list` cloned `owner_repo` on every frame; now uses `as_str()`.
- **Scroll reset allocation** - `reset_scroll_if_changed` allocated a String every tick to compare highlighted paths; now compares indices.
- **Primitive obsession in frontmatter parser** - `parse_frontmatter_fields` returned a positionally-coupled 4-tuple; now returns `PreviewContent` directly.

---

## v1.2.2 - 17-03-2026

### Changed

- **`EntityType` is now a proper enum** - entity types (`skill`, `agent`) were stringly-typed `&str` values throughout the codebase. Now a dedicated `EntityType` enum with `parse()` and `as_str()`, making illegal states unrepresentable.

### Fixed

- **Local entries with bare directory names** - `local skill bash-craftsman` produced a spurious "local entry needs: name path" warning because the parser only recognized paths ending in `.md` or containing `/`. Bare directory names are now correctly treated as paths when no explicit name is given.
- **GitHub API 403 no longer disguised as "repo not found"** - HTTP 403 (rate limit) and 401 (bad credentials) were silently treated the same as 404, producing a misleading "could not resolve owner/repo@main" error. Now surfaces a clear message pointing to `GITHUB_TOKEN` or `gh auth login`.

---

## v1.2.1 - 14-03-2026

### Added

- **Personal platform config** - platform preferences can now be stored in a user-global TOML config file (`~/.config/skillfile/config.toml`) instead of the committed Skillfile. Useful in shared repos where each developer uses different AI tools.
  - `skillfile init` now asks where to store platform config: personal (recommended for shared repos) or Skillfile (shared with team)
  - Existing config from both sources shown during `init` with labels ("Skillfile" / "personal config")
  - Precedence rule: Skillfile install targets always override personal config
  - All commands (`status`, `diff`, `pin`, `unpin`, `resolve`) fall back to personal config when Skillfile has no install lines
  - `install` prints "Using platform targets from personal config" when falling back
- **Smarter init outro** - when the Skillfile already has entries (e.g. after cloning), the wizard now tells you how many and suggests `skillfile install` as the next step.

### Changed

- **Binary size reduced** - release profile now uses `opt-level = "s"` (optimize for size), bringing the binary from ~4.2 MB to ~3.4 MB.
- **Personal config is the default init choice** - the destination picker now lists personal config first with a tip about avoiding merge conflicts in shared repos.
- **Status formatting extracted** - `format_entry_status` is now a standalone function, no behavior change.

### Fixed

- **"No install targets" in shared repos** - if a Skillfile had entries but no `install` lines (common when teams don't want to commit platform preferences), every command failed. Now falls back to personal config so each developer can set their own platforms without touching the shared Skillfile.

---

## v1.2.0 - 13-03-2026

### Added

- **Interactive init wizard** — `skillfile init` now uses a modern setup wizard (cliclack) with arrow-key navigation and space-to-toggle platform selection. No more typing platform names manually.
  - Scope picker: choose `local`, `global`, or `both` (adds both scopes per platform)
  - Entity type hints next to each platform ("skill, agent" or "skill only")
  - Existing platforms pre-selected when re-running `init` on a repo that already has a Skillfile
- **Clone flow guidance** — when you run `skillfile install` for the first time after cloning a repo, it now shows which platforms are configured and suggests `skillfile init` to add yours.

### Changed

- **`init` requires an interactive terminal** — running `init` in CI or piped input now errors with a clear message pointing to `skillfile add` as the non-interactive alternative.
- **CI pipeline restructured** — static checks (fmt + clippy) now gate test jobs, saving CI minutes on bad pushes. Functional tests run under coverage. macOS gets its own test job.
- **`registry.rs` split into modules** — the 1479-line file is now `registry/mod.rs`, `registry/agentskill.rs`, `registry/skillssh.rs`, `registry/skillhub.rs`.
- **Workspace-level clippy lints** — complexity thresholds (cognitive complexity, line count, nesting depth, argument count) are now enforced via `[workspace.lints.clippy]`.
- **Test crate restructured** — subprocess-based tests moved to a dedicated `tests/` workspace crate with shared binary-resolution helpers. Network tests wrapped with retry (3 attempts, 2s delay).

### Fixed

- **Stale binary in CI** — functional tests spawn the compiled `skillfile` binary as a subprocess. `cargo test` does not produce this binary, and the CI cache (keyed on `Cargo.lock`, not source hash) could serve one compiled from a previous commit. A pre-build step now ensures the binary is always fresh.

---

## v1.1.0 - 12-03-2026

### Added

- **Search & discovery** - find skills and agents across [agentskill.sh](https://agentskill.sh/), [skills.sh](https://skills.sh/), and [skillhub.club](https://skillhub.club/) from the CLI. Results are sorted by popularity and deduplicated across registries.
  - Interactive TUI with split-pane preview (default in a terminal)
  - Plain text and JSON output modes (`--no-interactive`, `--json`)
  - Filter by registry (`--registry`) or minimum security score (`--min-score`)
  - Select a result to add it directly to your Skillfile

- **4 new platform adapters** - deploy to 7 AI platforms from a single manifest:
  - Cursor (`.cursor/skills/`, `.cursor/agents/`)
  - Windsurf (`.windsurf/skills/`)
  - OpenCode (`.opencode/skills/`, `.opencode/agents/`)
  - GitHub Copilot (`.github/skills/`, `.github/agents/`)

- **Update notifications** - checks GitHub Releases in the background and shows a notice when a newer version is available. Cached for 24 hours, opt out with `SKILLFILE_NO_UPDATE_NOTIFIER=1`.

### Changed

- **README restructured** - replaced command reference tables with a Key Features section linking to dedicated docs. Added GitHub token callout in Quick Start, new Lock File and Search & Discovery sections, all 7 platforms in the Supported Platforms table.
- **Search results default to 20** (was 10) for better coverage across registries.
- **Per-registry result limiting removed** - search now fetches up to 100 results from each registry before applying the global limit, so results from smaller registries aren't drowned out.

### Fixed

- **Update notification now reliably displays** - switched from non-blocking `try_recv` to a 2-second timeout so the background check has time to complete before the process exits.
- **Removed sentinel cache write** that prevented update notices from appearing on subsequent runs within 24 hours.
- **Fixed test against wrong repo** - `list_repo_skill_entries_real_another_repo` was testing against a Jupyter notebook repo with no `.md` skill files.

---

## v1.0.1 — 2026-03-11

### Fixed

- **Local directory entries now deploy correctly** — `is_dir_entry()` only inspected GitHub `path_in_repo`, so local directory sources were silently treated as single files. `fs::copy(dir, file.md)` failed without error, and `install` printed success with nothing written. Now uses filesystem truth (`source.is_dir()`) as a fallback.
- **Renamed GitHub repos no longer fail silently** — when a repository has been renamed, `resolve_github_sha` now detects the rename via the GitHub API and tells you the new name, instead of a generic "could not resolve" error.

### Changed

- **Parallel sync** — `skillfile sync` and `skillfile install` now resolve SHAs and fetch entries in parallel using scoped threads. Manifests with many entries sync significantly faster.
- **HTTP redirect auth headers preserved** — ureq now keeps the `Authorization` header on same-host HTTPS redirects. This fixes 401 errors when GitHub returns a 301 for renamed repositories.
- Progress output is now atomic (full lines via `eprintln!`) — no more garbled interleaved output when entries sync in parallel.

---

## v0.9.0 — 2026-03-09

### Added

- **`skillfile pin --dry-run`** — preview what would be pinned without writing patches
- **`skillfile resolve --abort`** — clear pending conflict state without merging (escape hatch if you kill the editor mid-resolve)
- Quoted fields in the Skillfile — paths with spaces now work: `github skill "path with spaces/foo.md"`
- Inline comments — `github skill owner/repo path  # my note` now works correctly
- Duplicate entry name warnings during parsing
- Orphaned lock entry detection in `validate`
- Duplicate install target detection in `validate`

### Changed

- **Symlink mode removed** — `--link` flag is gone; all installs are now copy-only. This simplifies the patch system and the upcoming Rust rewrite.
- Lock file keys are now sorted deterministically (no more spurious git diffs when entries sync in different order)
- Better error on upstream 404 — now suggests checking that the path exists in the repo
- "Skillfile not found" errors now suggest running `skillfile init`
- Conflict errors now include SHA context and mention `resolve --abort`
- Entry names validated as filesystem-safe (`[a-zA-Z0-9._-]` only)
- Install scope validated (`global` or `local` only — unknown scopes now error instead of silently defaulting)
- UTF-8 BOM handling — Skillfiles saved with a byte order mark (common on Windows) now parse correctly
- Binary files in directory entries no longer crash sync

---

## v0.8.0 — 2026-03-09

### Changed

- All machine-managed state now lives under `.skillfile/` instead of being scattered at the repo root:
  - Upstream cache: `.skillfile/cache/` (was `.skillfile/`)
  - Pending conflict state: `.skillfile/conflict` (was `Skillfile.conflict`)
  - Your customisations: `.skillfile/patches/` (was `Skillfile.patches/`)
- `skillfile init` now writes the correct `.gitignore` entries automatically — no manual `.gitignore` editing required

---

## v0.7.0 — 2026-03-09

### Added

- **Gemini CLI adapter** — skills deploy to `.gemini/skills/`, agents to `.gemini/agents/`
- **Codex adapter** — skills deploy to `.codex/skills/` (Codex has no agent directory)
- One `Skillfile`, three tools: `claude-code`, `gemini-cli`, `codex`
- `skillfile init` now lists all registered adapters automatically

---

## v0.6.0 — 2026-03-09

### Changed

- Parallel file downloads — multiple entries are fetched concurrently
- SHA resolution cache — entries sharing the same repo+ref make only one API call
- Internal package restructure (no user-facing changes)
- Test suite restructured into unit / integration / functional layers

---

## v0.5.0 — 2026-03-09

### Added

- **`skillfile pin <name>`** — capture your edits to an installed upstream entry; changes survive future upstream updates
- **`skillfile unpin <name>`** — discard your customisations; revert to pure upstream on next install
- **`skillfile diff <name>`** — after a conflict, show what changed on the upstream side
- **`skillfile resolve <name>`** — three-way merge your customisations with upstream changes in `$MERGETOOL`
- `install` now silently applies patches after fetching and aborts loudly if upstream changes conflict with your customisations
- `install --update` auto-captures any local edits before re-fetching upstream
- `status` shows `[pinned]` and `[modified]` labels per entry

---

## v0.4.0 — 2026-03-09

### Added

- **`skillfile add`** — add an entry to the Skillfile without hand-editing it
- **`skillfile remove`** — remove an entry and clear its cache
- **`skillfile validate`** — check the Skillfile for syntax errors, unknown platforms, and duplicate names
- **`skillfile format`** — format and sort the Skillfile
- Directory entries — a GitHub path can now point to a directory; all files are fetched and deployed individually

---

## v0.3.0 — 2026-03-09

### Added

- **`skillfile install`** — fetch and deploy in one step
- **`skillfile init`** — interactive wizard to configure which platforms to install for
- `install  <platform>  <scope>` lines in the Skillfile configure deploy targets (written by `init`)
- Global scope (`~/.claude/`) and local scope (`.claude/` relative to repo root) both supported
- `--copy` flag to copy files instead of symlinking (now the default since v0.5.0)

---

## v0.2.0 — 2026-03-09

### Added

- **`Skillfile.lock`** — records the exact commit SHA for every upstream entry
- `sync` skips entries whose SHA already matches the lock
- **`skillfile status`** — shows which entries are locked, unlocked, or outdated
- Setup is now fully reproducible: `git clone` + `skillfile install` gives byte-identical results

---

## v0.1.0 — 2026-03-09

### Added

- `Skillfile` manifest format — line-oriented, space-delimited, human-editable
- `github`, `local`, and `url` source types
- `skill` and `agent` entity types
- **`skillfile sync`** — fetch community entries into `.skillfile/cache/`, write `.meta` files
- GitHub source fetches from `raw.githubusercontent.com` — no cloning required
