//! Discovery of npm packages tagged with the `agent-skills` keyword.

use serde::Deserialize;
use skillfile_core::error::SkillfileError;

use super::scrape::urlencoded;
use super::{Registry, RegistryId, RegistryPage, SearchQuery, SearchResult};

const NPM_SEARCH_API: &str = "https://registry.npmjs.org/-/v1/search";
const PAGE_SIZE: usize = 100;

pub struct Npm;

#[derive(Deserialize)]
struct ApiResponse {
    objects: Vec<ApiResult>,
    total: usize,
}

#[derive(Deserialize)]
struct ApiResult {
    package: Package,
}

#[derive(Deserialize)]
struct Package {
    name: String,
    description: Option<String>,
    publisher: Option<Publisher>,
    links: Option<PackageLinks>,
}

#[derive(Deserialize)]
struct Publisher {
    username: Option<String>,
}

#[derive(Deserialize)]
struct PackageLinks {
    repository: Option<String>,
}

impl Registry for Npm {
    fn id(&self) -> RegistryId {
        RegistryId::Npm
    }

    fn search_page(&self, q: &SearchQuery<'_>) -> Result<RegistryPage, SkillfileError> {
        let offset = (q.page.saturating_sub(1) as usize).saturating_mul(PAGE_SIZE);
        let text = urlencoded(&format!("keywords:agent-skills {}", q.query.trim()));
        let url = format!("{NPM_SEARCH_API}?text={text}&size={PAGE_SIZE}&from={offset}");
        let body = q.client.get_public_bytes(&url)?;
        let response: ApiResponse = serde_json::from_slice(&body).map_err(|error| {
            SkillfileError::Network(format!("failed to parse npmjs.com results: {error}"))
        })?;

        Ok(RegistryPage {
            has_more: !response.objects.is_empty()
                && offset.saturating_add(PAGE_SIZE) < response.total,
            total_hint: Some(response.total),
            items: response
                .objects
                .into_iter()
                .map(|result| result.package.into())
                .collect(),
        })
    }
}

impl From<Package> for SearchResult {
    fn from(package: Package) -> Self {
        let scope = package
            .name
            .strip_prefix('@')
            .and_then(|name| name.split_once('/'));
        let slug = scope.map_or_else(
            || urlencoded(&package.name),
            |(scope, name)| format!("@{}/{}", urlencoded(scope), urlencoded(name)),
        );
        let owner = package
            .publisher
            .and_then(|publisher| publisher.username)
            .unwrap_or_else(|| scope.map_or_else(String::new, |(scope, _)| scope.to_owned()));
        let source_repo = package
            .links
            .and_then(|links| github_repo(links.repository.as_deref()?));
        Self {
            name: package.name,
            owner,
            description: package.description,
            security_score: None,
            stars: None,
            url: format!("https://www.npmjs.com/package/{slug}"),
            registry: RegistryId::Npm,
            source_repo,
            source_path: None,
        }
    }
}

fn github_repo(link: &str) -> Option<String> {
    let link = link.trim().strip_prefix("git+").unwrap_or(link.trim());
    let prefixes = [
        "https://github.com/",
        "http://github.com/",
        "git://github.com/",
        "ssh://git@github.com/",
        "git@github.com:",
    ];
    let location = prefixes
        .iter()
        .find_map(|prefix| link.strip_prefix(prefix))?;
    let (owner, repo) = location
        .split(['#', '?'])
        .next()?
        .trim_end_matches('/')
        .split_once('/')?;
    let repo = repo.strip_suffix(".git").unwrap_or(repo);
    let valid = |part: &str| {
        !part.is_empty()
            && !matches!(part, "." | "..")
            && part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
    };
    (valid(owner) && valid(repo)).then(|| format!("{owner}/{repo}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::test_support::MockClient;

    #[test]
    fn search_maps_npm_metadata_and_advances_by_offset() {
        let client = MockClient::new(vec![
            Ok(r#"{"total":101,"objects":[{"package":{"name":"@example/reviewer","description":"Review a change","publisher":{"username":"example-bot"},"links":{"repository":"git+https://github.com/example/agent-catalog.git"}}}]}"#.into()),
            Ok(r#"{"total":101,"objects":[{"package":{"name":"@independent/notes"}}]}"#.into()),
        ]);
        let query = SearchQuery {
            client: &client,
            query: "  code + revue & résumé  ",
            page: 1,
        };
        let first = Npm.search_page(&query).unwrap();
        let second = Npm.search_page(&SearchQuery { page: 2, ..query }).unwrap();

        assert_eq!(first.total_hint, Some(101));
        assert!(first.has_more);
        assert!(!second.has_more);
        assert_eq!(
            serde_json::to_value(&first.items[0]).unwrap(),
            serde_json::json!({
                "name": "@example/reviewer",
                "owner": "example-bot",
                "description": "Review a change",
                "url": "https://www.npmjs.com/package/@example/reviewer",
                "registry": "npmjs.com",
                "source_repo": "example/agent-catalog",
                "security_score": null,
                "stars": null,
            }),
        );
        assert_eq!(second.items[0].owner, "independent");
        assert_eq!(second.items[0].source_repo, None);
        assert_eq!(client.requested_urls(), [
            "https://registry.npmjs.org/-/v1/search?text=keywords%3Aagent-skills+code+%2B+revue+%26+r%C3%A9sum%C3%A9&size=100&from=0",
            "https://registry.npmjs.org/-/v1/search?text=keywords%3Aagent-skills+code+%2B+revue+%26+r%C3%A9sum%C3%A9&size=100&from=100",
        ]);
    }

    #[test]
    fn blank_query_fetches_the_keyword_and_empty_page_exhausts_the_search() {
        let client = MockClient::new(vec![Ok(r#"{"total":300,"objects":[]}"#.into())]);
        let page = Npm
            .search_page(&SearchQuery {
                client: &client,
                query: "   ",
                page: 2,
            })
            .unwrap();
        assert!(page.items.is_empty());
        assert!(!page.has_more);
        assert_eq!(client.requested_urls(), ["https://registry.npmjs.org/-/v1/search?text=keywords%3Aagent-skills&size=100&from=100"]);
    }

    #[test]
    fn malformed_response_is_an_error() {
        let client = MockClient::new(vec![Ok("{}".into())]);
        let result = Npm.search_page(&SearchQuery {
            client: &client,
            query: "test",
            page: 1,
        });
        assert!(
            matches!(result, Err(SkillfileError::Network(message)) if message.contains("npmjs.com"))
        );
    }

    #[test]
    fn accepts_git_repository_links_without_inventing_coordinates() {
        assert_eq!(
            github_repo("git+ssh://git@github.com/example/agent-catalog.git#v1").as_deref(),
            Some("example/agent-catalog")
        );
        assert_eq!(
            github_repo("https://github.com/example/agent-catalog/").as_deref(),
            Some("example/agent-catalog")
        );
        assert_eq!(github_repo("https://gitlab.com/example/repo"), None);
        assert_eq!(
            github_repo("https://github.com/example/agent-catalog/tree/main"),
            None
        );
    }
}
