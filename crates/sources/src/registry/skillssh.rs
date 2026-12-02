//! skills.sh registry implementation.

use serde::Deserialize;

use crate::http::HttpClient;
use crate::resolver::{encode_path_segment, normalize_skill_key};
use skillfile_core::error::SkillfileError;

use super::scrape::{html_to_markdown, json_string_end, urlencoded};
use super::{Registry, RegistryId, RegistryPage, SearchQuery, SearchResult};

const SKILLSSH_API: &str = "https://skills.sh/api/search";
/// Larger values are silently capped to 200 by the API.
const SKILLSSH_MAX_LIMIT: usize = 200;

/// The skills.sh registry (public, no auth, minimal fields).
pub struct SkillsSh;

const GITHUB_RAW: &str = "https://raw.githubusercontent.com";

#[derive(Deserialize)]
struct ApiResponse {
    skills: Option<Vec<ApiResult>>,
    count: Option<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiResult {
    /// Full identifier: `owner/repo/skillId`.
    id: Option<String>,
    name: Option<String>,
    installs: Option<u32>,
    source: Option<String>,
}

fn skill_md_urls<'a>(repo: &'a str, name: &str, slug: &str) -> impl Iterator<Item = String> + 'a {
    let literal = encode_path_segment(name);
    // Human-readable names with spaces usually correspond to a hyphenated directory.
    let (first, second) = if name.contains(char::is_whitespace) {
        (slug.to_owned(), literal)
    } else {
        (literal, slug.to_owned())
    };
    let second = (first != second).then_some(second);
    std::iter::once(first)
        .chain(second)
        .filter(|segment| !matches!(segment.as_str(), "" | "." | ".."))
        .flat_map(move |segment| {
            [
                format!("{GITHUB_RAW}/{repo}/HEAD/skills/{segment}/SKILL.md"),
                format!("{GITHUB_RAW}/{repo}/HEAD/{segment}/SKILL.md"),
            ]
        })
}

fn unquote_word(word: &str) -> Option<&str> {
    match word.chars().next()? {
        delimiter @ ('\'' | '"') => word[1..].strip_suffix(delimiter),
        _ => Some(word),
    }
}

/// Recognize the top-level, single-token `name` in SKILL.md frontmatter.
fn root_skill_name(markdown: &str) -> Option<&str> {
    let mut lines = markdown.trim_start_matches('\u{feff}').trim_start().lines();
    if lines.next()?.trim_end() != "---" {
        return None;
    }
    let end = lines.clone().position(|line| line.trim_end() == "---")?;
    let mut names = lines.take(end).filter_map(|line| {
        let (key, value) = line.split_once(':')?;
        (unquote_word(key.trim_end())? == "name").then_some(value)
    });
    let mut words = names.next()?.split_ascii_whitespace();
    let name = words.next()?;
    if names.next().is_some() || words.next().is_some_and(|word| !word.starts_with('#')) {
        return None;
    }
    let name = unquote_word(name)?;
    (!name.is_empty()).then_some(name)
}

fn fetch_github_skill(client: &dyn HttpClient, item: &SearchResult) -> Option<String> {
    let repo = item.source_repo.as_deref()?;
    let name = item.name.as_str();
    let slug = normalize_skill_key(name);
    let fetch = |url: &str| String::from_utf8(client.get_bytes(url).ok()?).ok();
    skill_md_urls(repo, name, &slug)
        .find_map(|url| fetch(&url))
        .or_else(|| {
            let markdown = fetch(&format!("{GITHUB_RAW}/{repo}/HEAD/SKILL.md"))?;
            let declared_name = root_skill_name(&markdown)?;
            let registry_prefix = format!("https://skills.sh/{repo}/");
            let registered_slug = item
                .url
                .strip_prefix(&registry_prefix)
                .filter(|segment| !segment.is_empty() && !segment.contains('/'));
            let matches_item =
                declared_name == name || declared_name == registered_slug.unwrap_or(&slug);
            matches_item.then_some(markdown)
        })
}

/// Returns true if `prefix` looks like an RSC flight data header (`22:T46a`).
fn looks_like_rsc_prefix(prefix: &str) -> bool {
    let Some(colon) = prefix.find(':') else {
        return false;
    };
    let (id, rest) = (&prefix[..colon], &prefix[colon + 1..]);
    if id.is_empty() || rest.is_empty() {
        return false;
    }
    id.bytes().all(|b| b.is_ascii_digit())
        && rest.as_bytes()[0].is_ascii_alphabetic()
        && rest[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// Strip RSC flight data header from a decoded chunk.
///
/// RSC chunks have the format `{id}:{type}{hex_size},{content}`.
/// Example: `22:T46a,<h1>Kubernetes...` → `<h1>Kubernetes...`
fn strip_rsc_header(s: &str) -> &str {
    let Some(comma) = s.find(',') else { return s };
    let prefix = &s[..comma];
    if prefix.len() < 20 && looks_like_rsc_prefix(prefix) {
        &s[comma + 1..]
    } else {
        s
    }
}

/// Extract rendered skill content from a skills.sh Next.js RSC page.
///
/// The page streams content via `self.__next_f.push([1, "..."])` chunks.
/// The main content chunk contains the SKILL.md rendered as HTML. We
/// convert it to approximate markdown so the TUI preview can style it.
fn extract_rsc_content(html: &str) -> Option<String> {
    let prefix = "self.__next_f.push([1,";
    let mut pos = 0;
    while let Some(offset) = html[pos..].find(prefix) {
        let json_start = pos + offset + prefix.len();
        pos = json_start + 1;
        let Some(end) = json_string_end(&html[json_start..]) else {
            continue;
        };
        let Ok(decoded) = serde_json::from_str::<String>(&html[json_start..json_start + end])
        else {
            continue;
        };
        let content = strip_rsc_header(&decoded);
        if !content.contains("<h1>") && !content.contains("<h2>") {
            continue;
        }
        let text = html_to_markdown(content);
        if text.len() > 50 {
            return Some(text);
        }
    }
    None
}

/// Fetch skill content by scraping the skills.sh page directly.
///
/// Fallback when raw GitHub paths fail (repo uses non-standard layout).
fn scrape_skill_page(client: &dyn HttpClient, url: &str) -> Option<String> {
    let bytes = client.get_bytes(url).ok()?;
    let html = String::from_utf8(bytes).ok()?;
    extract_rsc_content(&html)
}

fn map_api_result(r: ApiResult) -> Option<SearchResult> {
    let name = r.name?;
    // skills.sh `source` field is `owner/repo` (GitHub coordinates)
    let source_repo = r.source;
    let owner = source_repo
        .as_deref()
        .and_then(|s| s.split('/').next())
        .unwrap_or("")
        .to_string();
    // URL uses the `id` field (owner/repo/skillId) when available.
    let url = match &r.id {
        Some(id) => format!("https://skills.sh/{id}"),
        None => format!("https://skills.sh/skills/{}", encode_path_segment(&name)),
    };
    Some(SearchResult {
        name,
        owner,
        description: None, // skills.sh doesn't return descriptions
        security_score: None,
        stars: r.installs,
        url,
        registry: RegistryId::SkillsSh,
        source_repo,
        source_path: None,
    })
}

impl Registry for SkillsSh {
    fn id(&self) -> RegistryId {
        RegistryId::SkillsSh
    }

    fn fetch_skill_content(&self, client: &dyn HttpClient, item: &SearchResult) -> Option<String> {
        fetch_github_skill(client, item).or_else(|| scrape_skill_page(client, &item.url))
    }

    /// skills.sh has no offset or page parameter, so everything comes in one
    /// request at the API's maximum `limit` (200); later pages are empty.
    fn search_page(&self, q: &SearchQuery<'_>) -> Result<RegistryPage, SkillfileError> {
        if q.page > 1 {
            return Ok(RegistryPage::default());
        }
        let (client, query) = (q.client, q.query);
        let url = format!(
            "{SKILLSSH_API}?q={}&limit={SKILLSSH_MAX_LIMIT}",
            urlencoded(query)
        );

        let bytes = client.get_bytes(&url)?;

        let body = String::from_utf8(bytes).map_err(|e| {
            SkillfileError::Network(format!("invalid UTF-8 in skills.sh response: {e}"))
        })?;

        let api: ApiResponse = serde_json::from_str(&body).map_err(|e| {
            SkillfileError::Network(format!("failed to parse skills.sh results: {e}"))
        })?;

        let results = api.skills.unwrap_or_default();
        let items: Vec<SearchResult> = results.into_iter().filter_map(map_api_result).collect();

        Ok(RegistryPage {
            total_hint: Some(api.count.unwrap_or(items.len())),
            has_more: false,
            items,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::test_support::MockClient;
    use crate::registry::SearchQuery;

    fn query<'a>(client: &'a MockClient, q: &'a str, page: u32) -> SearchQuery<'a> {
        SearchQuery {
            client,
            query: q,
            page,
        }
    }

    fn mock_response() -> String {
        r#"{
            "query": "docker",
            "searchType": "fuzzy",
            "skills": [
                {
                    "id": "dockerfan/docker-helper/docker-helper",
                    "skillId": "docker-helper",
                    "name": "docker-helper",
                    "installs": 500,
                    "source": "dockerfan/docker-helper"
                },
                {
                    "id": "k8suser/k8s-deploy/k8s-deploy",
                    "skillId": "k8s-deploy",
                    "name": "k8s-deploy",
                    "installs": 200,
                    "source": "k8suser/k8s-deploy"
                }
            ],
            "count": 2,
            "duration_ms": 35
        }"#
        .to_string()
    }

    #[test]
    fn search_parses_response() {
        let client = MockClient::new(vec![Ok(mock_response())]);
        let resp = SkillsSh.search_page(&query(&client, "docker", 1)).unwrap();
        assert_eq!(resp.items.len(), 2);
        assert_eq!(resp.total_hint, Some(2));
        assert_eq!(resp.items[0].name, "docker-helper");
        assert_eq!(resp.items[0].owner, "dockerfan");
        assert!(resp.items[0].description.is_none());
        assert_eq!(resp.items[0].stars, Some(500));
        assert_eq!(
            resp.items[0].url,
            "https://skills.sh/dockerfan/docker-helper/docker-helper"
        );
        assert_eq!(resp.items[0].registry, RegistryId::SkillsSh);
        assert_eq!(
            resp.items[0].source_repo.as_deref(),
            Some("dockerfan/docker-helper")
        );
    }

    #[test]
    fn first_page_requests_max_limit_and_is_final() {
        let client = MockClient::new(vec![Ok(mock_response())]);
        let resp = SkillsSh.search_page(&query(&client, "docker", 1)).unwrap();
        assert!(!resp.has_more);
        assert_eq!(
            client.requested_urls(),
            ["https://skills.sh/api/search?q=docker&limit=200"]
        );
    }

    #[test]
    fn later_pages_are_empty_without_a_request() {
        let client = MockClient::new(vec![]);
        let resp = SkillsSh.search_page(&query(&client, "docker", 2)).unwrap();
        assert!(resp.items.is_empty());
        assert!(!resp.has_more);
        assert_eq!(client.requested_urls(), Vec::<String>::new());
    }

    #[test]
    fn search_handles_empty_results() {
        let json = r#"{"skills": [], "count": 0}"#;
        let client = MockClient::new(vec![Ok(json.to_string())]);
        let resp = SkillsSh
            .search_page(&query(&client, "nonexistent", 1))
            .unwrap();
        assert_eq!(resp.items.len(), 0);
        assert_eq!(resp.total_hint, Some(0));
    }

    #[test]
    fn search_encodes_display_name_in_fallback_page_url() {
        let client = MockClient::new(vec![Ok(r#"{"skills":[{"name":"Cross Platform"}]}"#.into())]);
        let response = SkillsSh.search_page(&query(&client, "cross", 1)).unwrap();
        assert_eq!(
            response.items[0].url,
            "https://skills.sh/skills/Cross%20Platform"
        );
    }

    #[test]
    fn search_returns_unprefixed_network_error() {
        let client = MockClient::new(vec![Err("connection refused".to_string())]);

        let result = SkillsSh.search_page(&query(&client, "docker", 1));

        assert_eq!(result.unwrap_err().to_string(), "connection refused");
    }

    // -- fetch_skill_content tests (GitHub raw fetch with fallback) -------------

    fn make_search_result(name: &str, repo: Option<&str>) -> SearchResult {
        SearchResult {
            name: name.into(),
            owner: String::new(),
            description: None,
            security_score: None,
            stars: None,
            url: format!("https://skills.sh/owner/{name}/{name}"),
            registry: RegistryId::SkillsSh,
            source_repo: repo.map(String::from),
            source_path: None,
        }
    }

    #[test]
    fn fetch_skill_content_from_github_raw() {
        let md = "---\nname: docker-helper\n---\n# Docker Helper";
        let client = MockClient::new(vec![Ok(md.into())]);
        let item = make_search_result("docker-helper", Some("dockerfan/docker-helper"));
        let result = SkillsSh.fetch_skill_content(&client, &item);
        assert_eq!(result.as_deref(), Some(md));
        assert_eq!(
            client.requested_urls(),
            ["https://raw.githubusercontent.com/dockerfan/docker-helper/HEAD/skills/docker-helper/SKILL.md"]
        );
    }

    #[test]
    fn fetch_skill_content_normalizes_spaced_display_name() {
        let md = "---\nname: linkedin-profile-optimizer\n---\n# Profile optimizer";
        let client = MockClient::new(vec![Ok(md.into())]);
        let item = make_search_result("linkedin profile optimizer", Some("owner/repo"));
        assert_eq!(
            SkillsSh.fetch_skill_content(&client, &item).as_deref(),
            Some(md)
        );
        assert_eq!(
            client.requested_urls(),
            ["https://raw.githubusercontent.com/owner/repo/HEAD/skills/linkedin-profile-optimizer/SKILL.md"]
        );
    }

    #[test]
    fn fetch_skill_content_tries_encoded_directory_name() {
        let md = "---\nname: cross-platform\n---\n# Skill in a directory with a space";
        let client = MockClient::new(vec![Err("404".into()), Err("404".into()), Ok(md.into())]);
        let item = make_search_result("Cross Platform", Some("owner/repo"));
        assert_eq!(
            SkillsSh.fetch_skill_content(&client, &item).as_deref(),
            Some(md)
        );
        assert_eq!(
            client.requested_urls(),
            [
                "https://raw.githubusercontent.com/owner/repo/HEAD/skills/cross-platform/SKILL.md",
                "https://raw.githubusercontent.com/owner/repo/HEAD/cross-platform/SKILL.md",
                "https://raw.githubusercontent.com/owner/repo/HEAD/skills/Cross%20Platform/SKILL.md",
            ]
        );
    }

    #[test]
    fn fetch_skill_content_prioritizes_literal_name_without_spaces() {
        let md = "---\nname: review-tool\n---\n# Review tool";
        for (name, directory) in [("Review_Tool", "Review_Tool"), ("C++", "C%2B%2B")] {
            let client = MockClient::new(vec![Ok(md.into())]);
            let item = make_search_result(name, Some("owner/repo"));
            assert_eq!(
                SkillsSh.fetch_skill_content(&client, &item).as_deref(),
                Some(md)
            );
            assert_eq!(
                client.requested_urls(),
                [format!(
                    "https://raw.githubusercontent.com/owner/repo/HEAD/skills/{directory}/SKILL.md"
                )]
            );
        }
    }

    #[test]
    fn fetch_skill_content_fallback_paths() {
        let md = "---\nname: test\n---";
        let client = MockClient::new(vec![
            Err("404".into()), // skills/{name}/SKILL.md
            Ok(md.into()),     // {name}/SKILL.md
        ]);
        let item = make_search_result("test-skill", Some("owner/repo"));
        let result = SkillsSh.fetch_skill_content(&client, &item);
        assert_eq!(result.as_deref(), Some(md));
    }

    #[test]
    fn fetch_skill_content_falls_through_to_root() {
        let md = "---\r\n\"name\" : 'mono' # actual skill\r\n---\r\n# Root SKILL.md";
        let client = MockClient::new(vec![
            Err("404".into()), // skills/{name}/SKILL.md
            Err("404".into()), // {name}/SKILL.md
            Ok(md.into()),     // SKILL.md (root)
        ]);
        let item = make_search_result("mono", Some("owner/mono-repo"));
        let result = SkillsSh.fetch_skill_content(&client, &item);
        assert_eq!(result.as_deref(), Some(md));
    }

    #[test]
    fn fetch_skill_content_skips_root_for_another_skill() {
        let rsc_page = r#"self.__next_f.push([1,"<h1>Selected skill</h1><p>Enough text to render the selected skill in the preview pane.</p>"])"#;
        let client = MockClient::new(vec![
            Err("404".into()),
            Err("404".into()),
            Ok(
                "---\nname: root-skill\nmetadata:\n  name: selected-skill\n---\n# Wrong preview"
                    .into(),
            ),
            Ok(rsc_page.into()),
        ]);
        let item = make_search_result("selected-skill", Some("owner/selected-skill"));
        let result = SkillsSh.fetch_skill_content(&client, &item).unwrap();
        assert!(result.contains("Selected skill"), "{result}");
        assert_eq!(client.requested_urls().last(), Some(&item.url));
    }

    #[test]
    fn fetch_skill_content_matches_root_by_registry_id() {
        let mut item = make_search_result("C++ Desk Guide", Some("owner/repo"));
        item.url = "https://skills.sh/owner/repo/cplusplus-desk-guide".into();

        for (declared_name, matches) in [("cplusplus-desk-guide", true), ("c-desk-guide", false)] {
            let md = format!("---\nname: {declared_name}\n---\n# Desk Guide");
            let mut responses = vec![Err("404".into()); 4];
            responses.extend([Ok(md.clone()), Err("404".into())]);
            let client = MockClient::new(responses);
            assert_eq!(
                SkillsSh.fetch_skill_content(&client, &item).as_deref(),
                matches.then_some(md.as_str())
            );
        }
    }

    #[test]
    fn fetch_skill_content_without_source_repo_tries_page_scrape() {
        // No source_repo → skip GitHub raw paths, attempt page scrape.
        let client = MockClient::new(vec![Err("404".into())]); // page scrape fails
        let item = make_search_result("orphan", None);
        assert!(SkillsSh.fetch_skill_content(&client, &item).is_none());
    }

    #[test]
    fn fetch_skill_content_returns_none_when_all_paths_fail() {
        let client = MockClient::new(vec![
            Err("404".into()), // skills/{name}/SKILL.md
            Err("404".into()), // {name}/SKILL.md
            Err("404".into()), // SKILL.md
            Err("404".into()), // page scrape
        ]);
        let item = make_search_result("gone", Some("owner/repo"));
        assert!(SkillsSh.fetch_skill_content(&client, &item).is_none());
    }

    #[test]
    fn fetch_skill_content_falls_back_to_page_scrape() {
        let rsc_page = r#"<html><script>self.__next_f.push([1,"\u003ch1\u003eKubernetes Operations\u003c/h1\u003e\n\u003cp\u003eExpert knowledge for Kubernetes cluster management, deployment, and troubleshooting.\u003c/p\u003e"])</script></html>"#;
        let client = MockClient::new(vec![
            Err("404".into()),   // skills/{name}/SKILL.md
            Err("404".into()),   // {name}/SKILL.md
            Err("404".into()),   // SKILL.md
            Ok(rsc_page.into()), // page scrape succeeds
        ]);
        let item = make_search_result("k8s-ops", Some("owner/repo"));
        let result = SkillsSh.fetch_skill_content(&client, &item);
        let text = result.expect("should extract from page");
        assert!(
            text.contains("Kubernetes Operations"),
            "missing title: {text}"
        );
        assert!(text.contains("deployment"), "missing body: {text}");
    }

    // -- RSC extraction unit tests ---------------------------------------------

    #[test]
    fn extract_rsc_content_parses_html_chunk() {
        let html = r#"self.__next_f.push([1,"\u003ch1\u003eKubernetes Operations\u003c/h1\u003e\n\u003cp\u003eExpert knowledge for Kubernetes cluster management and troubleshooting.\u003c/p\u003e"])"#;
        let result = extract_rsc_content(html).expect("should parse");
        assert!(result.contains("Kubernetes Operations"));
        assert!(result.contains("Expert knowledge"));
        assert!(!result.contains("<h1>"), "tags should be stripped");
    }

    #[test]
    fn extract_rsc_content_skips_non_content_chunks() {
        let html = r#"self.__next_f.push([1,"$Sreact.fragment"])self.__next_f.push([1,"\u003ch2\u003eReal Content\u003c/h2\u003e\n\u003cp\u003eThis is the actual skill description with enough detail to pass the length check.\u003c/p\u003e"])"#;
        let result = extract_rsc_content(html).expect("should find content chunk");
        assert!(result.contains("Real Content"));
    }

    #[test]
    fn extract_rsc_content_returns_none_without_html() {
        let html = r#"self.__next_f.push([1,"just text no tags"])"#;
        assert!(extract_rsc_content(html).is_none());
    }

    #[test]
    fn strip_rsc_header_removes_prefix() {
        assert_eq!(strip_rsc_header("22:T46a,<h1>Title</h1>"), "<h1>Title</h1>");
    }

    #[test]
    fn strip_rsc_header_preserves_plain_text() {
        assert_eq!(strip_rsc_header("no prefix here"), "no prefix here");
    }

    #[test]
    fn strip_rsc_header_preserves_non_rsc_comma() {
        assert_eq!(strip_rsc_header("hello, world"), "hello, world");
    }

    #[test]
    fn extract_rsc_strips_flight_header() {
        let html = r#"self.__next_f.push([1,"22:T46a,\u003ch1\u003eKubernetes\u003c/h1\u003e\n\u003cp\u003eExpert knowledge for managing clusters and deployments.\u003c/p\u003e"])"#;
        let result = extract_rsc_content(html).expect("should parse");
        assert!(
            !result.starts_with("22:T"),
            "RSC header should be stripped: {result}"
        );
        assert!(result.contains("Kubernetes"), "missing content: {result}");
    }

    #[test]
    fn extract_rsc_preserves_markdown_structure() {
        let html = r#"self.__next_f.push([1,"\u003ch1\u003eKubernetes\u003c/h1\u003e\u003ch2\u003eQuick Start\u003c/h2\u003e\u003cul\u003e\u003cli\u003eFirst step\u003c/li\u003e\u003cli\u003eSecond step\u003c/li\u003e\u003c/ul\u003e"])"#;
        let result = extract_rsc_content(html).expect("should parse");
        assert!(result.contains("# Kubernetes"), "missing h1: {result}");
        assert!(result.contains("## Quick Start"), "missing h2: {result}");
        assert!(result.contains("- First step"), "missing list: {result}");
    }
}
