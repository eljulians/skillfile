//! GitHub topic search (repositories tagged `agent-skills`).
//!
//! Results are repositories, not individual skills, so `source_path` is left
//! empty and the add flow discovers the skill path inside the repo.

use serde::Deserialize;

use skillfile_core::error::SkillfileError;

use super::scrape::urlencoded;
use super::{Registry, RegistryId, RegistryPage, SearchQuery, SearchResult};

const GITHUB_SEARCH_API: &str = "https://api.github.com/search/repositories";
const TOPIC: &str = "agent-skills";
const PER_PAGE: usize = 100;
/// GitHub search never returns results past the first 1000.
const MAX_RESULTS: usize = 1000;

/// GitHub repositories tagged with the `agent-skills` topic. Opt-in via
/// `--registry github.com`; uses the GitHub token when one is configured.
pub struct GithubTopic;

#[derive(Deserialize)]
struct ApiResponse {
    total_count: usize,
    items: Vec<ApiRepo>,
}

#[derive(Deserialize)]
struct ApiRepo {
    name: String,
    full_name: String,
    owner: ApiOwner,
    description: Option<String>,
    stargazers_count: Option<u32>,
    html_url: String,
}

#[derive(Deserialize)]
struct ApiOwner {
    login: String,
}

fn search_url(query: &str, page: u32) -> String {
    let topic = format!("topic:{TOPIC}");
    let q = match urlencoded(query) {
        terms if terms.is_empty() => topic,
        terms => format!("{topic}+{terms}"),
    };
    format!("{GITHUB_SEARCH_API}?q={q}&sort=stars&per_page={PER_PAGE}&page={page}")
}

fn map_repo(r: ApiRepo) -> SearchResult {
    SearchResult {
        name: r.name,
        owner: r.owner.login,
        description: r.description,
        security_score: None,
        stars: r.stargazers_count,
        url: r.html_url,
        registry: RegistryId::GithubTopic,
        source_repo: Some(r.full_name),
        source_path: None,
    }
}

impl Registry for GithubTopic {
    fn id(&self) -> RegistryId {
        RegistryId::GithubTopic
    }

    fn search_page(&self, q: &SearchQuery<'_>) -> Result<RegistryPage, SkillfileError> {
        // `get_json` attaches the GitHub token, surfaces 403 rate limits, and
        // maps 422 (invalid search query) to `None`.
        let Some(body) = q.client.get_json(&search_url(q.query, q.page))? else {
            return Ok(RegistryPage::default());
        };
        let api: ApiResponse = serde_json::from_str(&body).map_err(|e| {
            SkillfileError::Network(format!("failed to parse GitHub search results: {e}"))
        })?;
        let reachable = api.total_count.min(MAX_RESULTS);
        Ok(RegistryPage {
            has_more: (q.page as usize) * PER_PAGE < reachable,
            total_hint: Some(api.total_count),
            items: api.items.into_iter().map(map_repo).collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::test_support::MockClient;

    const RESPONSE: &str = r#"{
        "total_count": 120,
        "incomplete_results": false,
        "items": [
            {
                "name": "infra-skills",
                "full_name": "acme/infra-skills",
                "owner": {"login": "acme"},
                "description": "Terraform and Kubernetes skills",
                "stargazers_count": 42,
                "html_url": "https://github.com/acme/infra-skills"
            },
            {
                "name": "bare",
                "full_name": "bob/bare",
                "owner": {"login": "bob"},
                "description": null,
                "html_url": "https://github.com/bob/bare"
            }
        ]
    }"#;

    fn query<'a>(client: &'a MockClient, text: &'a str, page: u32) -> SearchQuery<'a> {
        SearchQuery {
            client,
            query: text,
            page,
        }
    }

    fn first_page() -> RegistryPage {
        let client = MockClient::new(vec![Ok(RESPONSE.to_string())]);
        GithubTopic
            .search_page(&query(&client, "terraform", 1))
            .unwrap()
    }

    #[test]
    fn search_maps_repo_to_result() {
        let first = &first_page().items[0];
        assert_eq!(first.name, "infra-skills");
        assert_eq!(first.owner, "acme");
        assert_eq!(
            first.description.as_deref(),
            Some("Terraform and Kubernetes skills")
        );
        assert_eq!(first.stars, Some(42));
        assert_eq!(first.url, "https://github.com/acme/infra-skills");
        assert_eq!(first.registry, RegistryId::GithubTopic);
    }

    #[test]
    fn search_result_points_at_repo_without_path() {
        let page = first_page();
        assert_eq!(
            page.items[0].source_repo.as_deref(),
            Some("acme/infra-skills")
        );
        assert_eq!(page.items[0].source_path, None);
        assert_eq!(page.items[1].stars, None);
        assert_eq!(page.items[1].description, None);
    }

    #[test]
    fn search_reports_total_and_more_pages() {
        let page = first_page();
        assert_eq!(page.total_hint, Some(120));
        assert!(page.has_more);
    }

    #[test]
    fn search_url_scopes_to_topic_and_page() {
        let client = MockClient::new(vec![Ok(RESPONSE.to_string())]);
        GithubTopic
            .search_page(&query(&client, "code review", 2))
            .unwrap();
        assert_eq!(
            client.requested_urls(),
            ["https://api.github.com/search/repositories\
                 ?q=topic:agent-skills+code+review&sort=stars&per_page=100&page=2"]
        );
    }

    #[test]
    fn search_url_with_blank_query_is_topic_only() {
        assert_eq!(
            search_url("  ", 1),
            "https://api.github.com/search/repositories\
             ?q=topic:agent-skills&sort=stars&per_page=100&page=1"
        );
    }

    #[test]
    fn last_page_stops_paging() {
        let client = MockClient::new(vec![Ok(RESPONSE.to_string())]);
        let page = GithubTopic
            .search_page(&query(&client, "terraform", 3))
            .unwrap();
        assert!(!page.has_more);
    }

    #[test]
    fn paging_stops_at_github_result_cap() {
        let body = r#"{"total_count": 5000, "items": []}"#;
        let client = MockClient::new(vec![Ok(body.to_string()), Ok(body.to_string())]);
        assert!(
            GithubTopic
                .search_page(&query(&client, "x", 9))
                .unwrap()
                .has_more
        );
        assert!(
            !GithubTopic
                .search_page(&query(&client, "x", 10))
                .unwrap()
                .has_more
        );
    }

    #[test]
    fn malformed_response_is_an_error() {
        let client = MockClient::new(vec![Ok(r#"{"message": "nope"}"#.to_string())]);
        let result = GithubTopic.search_page(&query(&client, "x", 1));
        assert!(matches!(
            result,
            Err(SkillfileError::Network(msg)) if msg.contains("GitHub search")
        ));
    }
}
