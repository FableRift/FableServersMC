use crate::models::{
    ContentVersion, GalleryImage, ProjectDetail, SearchHit, SearchParams, SearchResult,
    VersionDependency, VersionFile,
};
use serde_json::Value;
use std::collections::HashMap;

pub const MODRINTH: &str = "https://api.modrinth.com/v2";

fn s(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string()
}

fn opt_s(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(|x| x.as_str()).map(|x| x.to_string())
}

fn u(v: &Value, key: &str) -> u64 {
    v.get(key).and_then(|x| x.as_u64()).unwrap_or(0)
}

fn str_list(v: &Value, key: &str) -> Vec<String> {
    v.get(key)
        .and_then(|x| x.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

async fn modrinth_get(
    client: &reqwest::Client,
    url: &str,
    query: &[(String, String)],
) -> Result<Value, String> {
    let resp = client
        .get(url)
        .query(query)
        .send()
        .await
        .map_err(|e| format!("Could not reach Modrinth: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        let short: String = body.chars().take(300).collect();
        return Err(format!("Modrinth request failed ({status}): {short}"));
    }
    resp.json::<Value>()
        .await
        .map_err(|e| format!("Invalid response from Modrinth: {e}"))
}

async fn modrinth_post(client: &reqwest::Client, url: &str, body: &Value) -> Result<Value, String> {
    let resp = client
        .post(url)
        .json(body)
        .send()
        .await
        .map_err(|e| format!("Could not reach Modrinth: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        let short: String = body.chars().take(300).collect();
        return Err(format!("Modrinth request failed ({status}): {short}"));
    }
    resp.json::<Value>()
        .await
        .map_err(|e| format!("Invalid response from Modrinth: {e}"))
}

pub async fn search(
    client: &reqwest::Client,
    params: &SearchParams,
) -> Result<SearchResult, String> {
    let mut facets: Vec<Vec<String>> = Vec::new();
    let ptype = if params.project_type.is_empty() {
        "mod"
    } else {
        params.project_type.as_str()
    };
    facets.push(vec![format!("project_type:{ptype}")]);
    if let Some(gv) = params.game_version.as_ref().filter(|s| !s.is_empty()) {
        facets.push(vec![format!("versions:{gv}")]);
    }
    if matches!(ptype, "mod" | "plugin" | "modpack" | "shader") {
        let mut loaders: Vec<String> = params
            .loaders
            .clone()
            .unwrap_or_default()
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect();
        if loaders.is_empty() {
            if let Some(loader) = params.loader.as_ref().filter(|s| !s.is_empty()) {
                loaders.push(loader.clone());
            }
        }
        if !loaders.is_empty() {
            // Loaders are OR-ed within a single facet array (e.g. Paper + Spigot + Bukkit).
            facets.push(loaders.iter().map(|l| format!("categories:{l}")).collect());
        }
    }
    if params.server_only.unwrap_or(false) {
        facets.push(vec![
            "server_side:required".into(),
            "server_side:optional".into(),
        ]);
    }
    let facets_json = serde_json::to_string(&facets).map_err(|e| e.to_string())?;
    let offset = params.offset.unwrap_or(0).min(5000);
    let limit = params.limit.unwrap_or(20).clamp(1, 50);
    let sort = match params.sort.as_deref().unwrap_or("relevance") {
        "downloads" => "downloads",
        "follows" => "follows",
        "newest" => "newest",
        "updated" => "updated",
        _ => "relevance",
    };
    let query = vec![
        ("query".to_string(), params.query.clone()),
        ("facets".to_string(), facets_json),
        ("index".to_string(), sort.to_string()),
        ("offset".to_string(), offset.to_string()),
        ("limit".to_string(), limit.to_string()),
    ];
    let value = modrinth_get(client, &format!("{MODRINTH}/search"), &query).await?;
    let hits: Vec<SearchHit> = value
        .get("hits")
        .and_then(|h| h.as_array())
        .map(|arr| {
            arr.iter()
                .map(|h| SearchHit {
                    project_id: s(h, "project_id"),
                    slug: s(h, "slug"),
                    title: s(h, "title"),
                    description: s(h, "description"),
                    author: s(h, "author"),
                    icon_url: opt_s(h, "icon_url"),
                    downloads: u(h, "downloads"),
                    follows: u(h, "follows"),
                    project_type: s(h, "project_type"),
                    categories: str_list(h, "categories"),
                    display_categories: str_list(h, "display_categories"),
                    versions: str_list(h, "versions"),
                    date_updated: s(h, "date_modified"),
                    client_side: s(h, "client_side"),
                    server_side: s(h, "server_side"),
                    license: s(h, "license"),
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(SearchResult {
        hits,
        offset: u(&value, "offset") as u32,
        limit: u(&value, "limit") as u32,
        total_hits: u(&value, "total_hits"),
    })
}

pub async fn project(client: &reqwest::Client, id_or_slug: &str) -> Result<ProjectDetail, String> {
    let value = modrinth_get(client, &format!("{MODRINTH}/project/{id_or_slug}"), &[]).await?;
    let license = value
        .get("license")
        .and_then(|l| l.get("id").or_else(|| l.get("name")))
        .and_then(|l| l.as_str())
        .unwrap_or("Unknown")
        .to_string();
    let gallery = value
        .get("gallery")
        .and_then(|g| g.as_array())
        .map(|arr| {
            arr.iter()
                .map(|g| GalleryImage {
                    url: s(g, "url"),
                    featured: g.get("featured").and_then(|x| x.as_bool()).unwrap_or(false),
                    title: opt_s(g, "title"),
                    description: opt_s(g, "description"),
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(ProjectDetail {
        id: s(&value, "id"),
        slug: s(&value, "slug"),
        title: s(&value, "title"),
        description: s(&value, "description"),
        body: s(&value, "body"),
        icon_url: opt_s(&value, "icon_url"),
        project_type: s(&value, "project_type"),
        downloads: u(&value, "downloads"),
        follows: u(&value, "followers"),
        categories: str_list(&value, "categories"),
        loaders: str_list(&value, "loaders"),
        game_versions: str_list(&value, "game_versions"),
        client_side: s(&value, "client_side"),
        server_side: s(&value, "server_side"),
        license,
        source_url: opt_s(&value, "source_url"),
        issues_url: opt_s(&value, "issues_url"),
        wiki_url: opt_s(&value, "wiki_url"),
        discord_url: opt_s(&value, "discord_url"),
        published: s(&value, "published"),
        updated: s(&value, "updated"),
        gallery,
    })
}

/// Fetches several projects concurrently (bounded concurrency, one retry on transient
/// failures). Used by the launcher-instance importer to check server-side support.
pub async fn projects(client: &reqwest::Client, ids: &[String]) -> HashMap<String, ProjectDetail> {
    use futures_util::stream::{self, StreamExt};
    let results: Vec<(String, Option<ProjectDetail>)> =
        stream::iter(ids.iter().cloned().map(|id| {
            let client = client.clone();
            async move {
                for attempt in 0..2 {
                    match project(&client, &id).await {
                        Ok(p) => return (id, Some(p)),
                        Err(_) if attempt == 0 => {
                            tokio::time::sleep(std::time::Duration::from_millis(650)).await
                        }
                        Err(_) => return (id, None),
                    }
                }
                (id, None)
            }
        }))
        .buffer_unordered(4)
        .collect()
        .await;
    results
        .into_iter()
        .filter_map(|(id, p)| p.map(|p| (id, p)))
        .collect()
}

pub fn parse_version(v: &Value) -> ContentVersion {
    let files = v
        .get("files")
        .and_then(|f| f.as_array())
        .map(|arr| {
            arr.iter()
                .map(|f| {
                    let mut hashes = HashMap::new();
                    if let Some(obj) = f.get("hashes").and_then(|h| h.as_object()) {
                        for (k, val) in obj {
                            if let Some(hv) = val.as_str() {
                                hashes.insert(k.clone(), hv.to_string());
                            }
                        }
                    }
                    VersionFile {
                        filename: s(f, "filename"),
                        url: s(f, "url"),
                        primary: f.get("primary").and_then(|p| p.as_bool()).unwrap_or(false),
                        size: u(f, "size"),
                        hashes,
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    let dependencies = v
        .get("dependencies")
        .and_then(|d| d.as_array())
        .map(|arr| {
            arr.iter()
                .map(|d| VersionDependency {
                    version_id: opt_s(d, "version_id"),
                    project_id: opt_s(d, "project_id"),
                    dependency_type: s(d, "dependency_type"),
                    file_name: opt_s(d, "file_name"),
                })
                .collect()
        })
        .unwrap_or_default();
    ContentVersion {
        id: s(v, "id"),
        project_id: s(v, "project_id"),
        name: s(v, "name"),
        version_number: s(v, "version_number"),
        version_type: s(v, "version_type"),
        game_versions: str_list(v, "game_versions"),
        loaders: str_list(v, "loaders"),
        date_published: s(v, "date_published"),
        downloads: u(v, "downloads"),
        changelog: opt_s(v, "changelog"),
        dependencies,
        files,
    }
}

pub async fn versions(
    client: &reqwest::Client,
    project_id: &str,
    game_version: Option<&str>,
    loader: Option<&str>,
) -> Result<Vec<ContentVersion>, String> {
    let mut query: Vec<(String, String)> = Vec::new();
    if let Some(gv) = game_version.filter(|s| !s.is_empty()) {
        query.push((
            "game_versions".into(),
            serde_json::to_string(&vec![gv]).unwrap_or_default(),
        ));
    }
    if let Some(l) = loader.filter(|s| !s.is_empty()) {
        query.push((
            "loaders".into(),
            serde_json::to_string(&vec![l]).unwrap_or_default(),
        ));
    }
    let value = modrinth_get(
        client,
        &format!("{MODRINTH}/project/{project_id}/version"),
        &query,
    )
    .await?;
    Ok(value
        .as_array()
        .into_iter()
        .flatten()
        .map(parse_version)
        .collect())
}

pub async fn version(client: &reqwest::Client, version_id: &str) -> Result<ContentVersion, String> {
    let value = modrinth_get(client, &format!("{MODRINTH}/version/{version_id}"), &[]).await?;
    Ok(parse_version(&value))
}

async fn version_files_request(
    client: &reqwest::Client,
    url: &str,
    hashes: &[String],
    loaders: Option<&[String]>,
    game_versions: Option<&[String]>,
) -> Result<HashMap<String, ContentVersion>, String> {
    if hashes.is_empty() {
        return Ok(HashMap::new());
    }
    let mut body = serde_json::Map::new();
    body.insert("hashes".into(), serde_json::json!(hashes));
    body.insert("algorithm".into(), serde_json::json!("sha512"));
    if let Some(l) = loaders {
        body.insert("loaders".into(), serde_json::json!(l));
    }
    if let Some(g) = game_versions {
        body.insert("game_versions".into(), serde_json::json!(g));
    }
    let value = modrinth_post(client, url, &Value::Object(body)).await?;
    let mut out = HashMap::new();
    if let Some(obj) = value.as_object() {
        for (hash, ver) in obj {
            if !ver.is_null() {
                out.insert(hash.clone(), parse_version(ver));
            }
        }
    }
    Ok(out)
}

pub async fn version_files_update(
    client: &reqwest::Client,
    hashes: &[String],
    loaders: &[String],
    game_versions: &[String],
) -> Result<HashMap<String, ContentVersion>, String> {
    version_files_request(
        client,
        &format!("{MODRINTH}/version_files/update"),
        hashes,
        Some(loaders),
        Some(game_versions),
    )
    .await
}

pub async fn version_files_lookup(
    client: &reqwest::Client,
    hashes: &[String],
) -> Result<HashMap<String, ContentVersion>, String> {
    version_files_request(
        client,
        &format!("{MODRINTH}/version_files"),
        hashes,
        None,
        None,
    )
    .await
}
