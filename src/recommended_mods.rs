use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default)]
pub struct ModList {
    pub essential: Vec<String>,
    pub optional: Vec<String>,
}

fn version_parts(version: &str) -> Option<Vec<u64>> {
    version
        .strip_prefix('v')
        .unwrap_or(version)
        .split('.')
        .map(|part| part.parse().ok())
        .collect()
}

fn version_cmp(a: &str, b: &str) -> Option<std::cmp::Ordering> {
    let mut a = version_parts(a)?;
    let mut b = version_parts(b)?;
    while a.len() < b.len() {
        a.push(0);
    }
    while b.len() < a.len() {
        b.push(0);
    }
    Some(a.cmp(&b))
}

fn block_matches(selector: &str, selected: &str) -> bool {
    let selector = selector.trim();
    if selector.ends_with('+') {
        let minimum = selector.strip_suffix('+').unwrap_or(selector).trim();
        return version_cmp(selected, minimum).is_some_and(|cmp| cmp.is_ge());
    }
    if let Some((start, end)) = selector.split_once("->") {
        return version_cmp(selected, start.trim()).is_some_and(|cmp| cmp.is_ge())
            && (end.trim().eq_ignore_ascii_case("Latest")
                || version_cmp(selected, end.trim()).is_some_and(|cmp| cmp.is_le()));
    }
    selector == selected
}

pub fn lookup(loader: &str, version: &str) -> Option<ModList> {
    let source = include_str!("../tmp/versions-mods.txt");
    let mut current_loader = String::new();
    let mut current_list: Option<ModList> = None;
    let mut section = "";
    let mut result = None;
    for line in source.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with("==========") {
            current_loader = line.trim_matches('=').trim().to_owned();
            current_list = None;
            continue;
        }
        if let Some((header, _)) = line.split_once(": {") {
            let (block_loader, selector) = header.split_once(' ')?;
            current_loader = block_loader.to_owned();
            current_list = if current_loader.eq_ignore_ascii_case(loader)
                && block_matches(selector, version)
            {
                Some(ModList::default())
            } else {
                None
            };
            section = "";
            continue;
        }
        if line == "}" {
            if let Some(list) = current_list.take() {
                result = Some(list);
            }
            continue;
        }
        if line.starts_with('#') {
            section = if line == "# Essential" || line.starts_with("# OptiFine") {
                "essential"
            } else if line == "# Optional" {
                "optional"
            } else {
                ""
            };
            continue;
        }
        if let Some(url) = line.strip_prefix("https://") {
            if current_loader.eq_ignore_ascii_case(loader) {
                if let Some(list) = current_list.as_mut() {
                    let url = format!("https://{url}");
                    match section {
                        "essential" => list.essential.push(url),
                        "optional" => list.optional.push(url),
                        _ => {}
                    }
                }
            }
        }
    }
    result
}

pub async fn resolve_titles(urls: Vec<String>) -> Vec<String> {
    let Ok(client) = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(12))
        .user_agent(concat!("Catstrolith/", env!("CARGO_PKG_VERSION")))
        .build()
    else {
        return vec!["Could not load mod names".into()];
    };
    let mut titles = Vec::new();
    for url in urls {
        if url.starts_with("https://optifine.net/") {
            let title = file_name(&url).unwrap_or_else(|| "OptiFine".into());
            titles.push(
                title
                    .strip_suffix(".jar")
                    .unwrap_or(&title)
                    .replace('_', " "),
            );
            continue;
        }
        let Some(slug) = reqwest::Url::parse(&url).ok().and_then(|parsed| {
            parsed
                .path_segments()?
                .filter(|part| !part.is_empty())
                .last()
                .map(str::to_owned)
        }) else {
            continue;
        };
        let title = if let Ok(response) = client
            .get(format!("https://api.modrinth.com/v2/project/{slug}"))
            .send()
            .await
        {
            if let Ok(response) = response.error_for_status() {
                response
                    .json::<serde_json::Value>()
                    .await
                    .ok()
                    .and_then(|project| project["title"].as_str().map(str::to_owned))
            } else {
                None
            }
        } else {
            None
        };
        titles.push(title.unwrap_or_else(|| "Mod name unavailable".into()));
    }
    titles
}

fn file_name(url: &str) -> Option<String> {
    let parsed = reqwest::Url::parse(url).ok()?;
    parsed
        .query_pairs()
        .find(|(key, _)| key == "f")
        .map(|(_, value)| value.into_owned())
}

fn is_optifine_mirror(url: &str) -> bool {
    reqwest::Url::parse(url).is_ok_and(|parsed| {
        parsed
            .host_str()
            .is_some_and(|host| host.eq_ignore_ascii_case("cdn.kattosaur.us"))
            && parsed.path().starts_with("/catstrolith/binaries/optifine/")
    })
}

fn direct_jar_name(url: &str) -> Option<String> {
    let parsed = reqwest::Url::parse(url).ok()?;
    let name = parsed
        .path_segments()?
        .filter(|part| !part.is_empty())
        .last()?;
    let name = name.to_owned();
    name.to_ascii_lowercase().ends_with(".jar").then_some(name)
}

async fn fetch_project(client: &reqwest::Client, id: &str) -> Result<serde_json::Value, String> {
    client
        .get(format!("https://api.modrinth.com/v2/project/{id}"))
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())
}

async fn install_project(
    client: &reqwest::Client,
    project_id: &str,
    game_version: &str,
    loader: &str,
    dir: &Path,
    visited: &mut HashSet<String>,
    skipped: &mut Vec<String>,
) {
    if !visited.insert(project_id.to_owned()) {
        return;
    }
    let title = fetch_project(client, project_id)
        .await
        .ok()
        .and_then(|p| p["title"].as_str().map(str::to_owned))
        .unwrap_or_else(|| project_id.to_owned());
    let loaders = match loader {
        "Fabric" => "fabric",
        "Forge" => "forge",
        "NeoForge" => "neoforge",
        "Quilt" => "quilt",
        _ => "",
    };
    let req = client
        .get(format!(
            "https://api.modrinth.com/v2/project/{project_id}/version"
        ))
        .query(&[
            ("game_versions", format!("[\"{game_version}\"]")),
            ("loaders", format!("[\"{loaders}\"]")),
        ]);
    let version_list: serde_json::Value = match req
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())
    {
        Ok(r) => match r.json().await {
            Ok(v) => v,
            Err(e) => {
                skipped.push(format!("{title}: {e}"));
                return;
            }
        },
        Err(e) => {
            skipped.push(format!("{title}: {e}"));
            return;
        }
    };
    let versions = version_list
        .as_array()
        .into_iter()
        .flatten()
        .filter(|v| {
            v["game_versions"]
                .as_array()
                .is_some_and(|a| a.iter().any(|x| x.as_str() == Some(game_version)))
                && v["loaders"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|x| x.as_str() == Some(loaders)))
        })
        .collect::<Vec<_>>();
    let version = versions
        .iter()
        .find(|v| v["version_type"].as_str() == Some("release"))
        .or_else(|| versions.first());
    let Some(version) = version else {
        skipped.push(format!(
            "{title}: no compatible build for {loader} {game_version}"
        ));
        return;
    };
    let mut deps = Vec::new();
    for dependency in version["dependencies"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| d["dependency_type"].as_str() == Some("required"))
    {
        if let Some(id) = dependency["project_id"].as_str() {
            deps.push(id.to_owned());
        } else if let Some(version_id) = dependency["version_id"].as_str() {
            match client
                .get(format!("https://api.modrinth.com/v2/version/{version_id}"))
                .send()
                .await
            {
                Ok(response) if response.status().is_success() => {
                    match response.json::<serde_json::Value>().await {
                        Ok(value) if value["project_id"].as_str().is_some() => {
                            deps.push(value["project_id"].as_str().unwrap().to_owned())
                        }
                        _ => skipped.push(format!(
                            "{title}: could not resolve required dependency {version_id}"
                        )),
                    }
                }
                _ => skipped.push(format!(
                    "{title}: could not resolve required dependency {version_id}"
                )),
            }
        }
    }
    let file = version["files"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|f| f["primary"].as_bool() == Some(true))
        .or_else(|| version["files"].as_array().and_then(|a| a.first()));
    let Some(file) = file else {
        skipped.push(format!("{title}: compatible build has no file"));
        return;
    };
    let Some(url) = file["url"].as_str() else {
        skipped.push(format!("{title}: compatible build has no download URL"));
        return;
    };
    let name = file["filename"].as_str().unwrap_or("mod.jar");
    match client
        .get(url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())
    {
        Ok(r) => match r.bytes().await {
            Ok(bytes) if bytes.starts_with(b"PK") => {
                let _ = std::fs::create_dir_all(dir);
                let safe = PathBuf::from(name)
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                if let Err(e) = std::fs::write(dir.join(safe), bytes) {
                    skipped.push(format!("{title}: {e}"));
                }
            }
            Ok(_) => skipped.push(format!("{title}: response was not a JAR")),
            Err(e) => skipped.push(format!("{title}: {e}")),
        },
        Err(e) => skipped.push(format!("{title}: {e}")),
    }
    for dep in deps {
        Box::pin(install_project(
            client,
            &dep,
            game_version,
            loader,
            dir,
            visited,
            skipped,
        ))
        .await;
    }
}

pub async fn install_urls(
    urls: Vec<String>,
    game_version: String,
    loader: String,
    dir: PathBuf,
) -> Vec<String> {
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(90))
        .user_agent(concat!("Catstrolith/", env!("CARGO_PKG_VERSION")))
        .build()
    {
        Ok(client) => client,
        Err(e) => return vec![format!("Could not create download client: {e}")],
    };
    let mut skipped = Vec::new();
    let mut visited = HashSet::new();
    for url in urls {
        if url.starts_with("https://modrinth.com/") {
            let Some(id) = reqwest::Url::parse(&url).ok().and_then(|u| {
                u.path_segments()?
                    .filter(|s| !s.is_empty())
                    .last()
                    .map(str::to_owned)
            }) else {
                skipped.push(format!("{url}: invalid Modrinth URL"));
                continue;
            };
            install_project(
                &client,
                &id,
                &game_version,
                &loader,
                &dir,
                &mut visited,
                &mut skipped,
            )
            .await;
        } else if url.starts_with("https://optifine.net/") || is_optifine_mirror(&url) {
            let name = if url.starts_with("https://optifine.net/") {
                file_name(&url)
            } else {
                direct_jar_name(&url)
            };
            let Some(name) = name else {
                skipped.push(format!("{url}: no JAR filename in link"));
                continue;
            };
            match client
                .get(&url)
                .send()
                .await
                .and_then(|r| r.error_for_status())
                .map_err(|e| e.to_string())
            {
                Ok(r) => match r.bytes().await {
                    Ok(bytes)
                        if bytes.starts_with(b"PK")
                            && name.to_ascii_lowercase().ends_with(".jar") =>
                    {
                        let _ = std::fs::create_dir_all(&dir);
                        if let Err(e) = std::fs::write(dir.join(name), bytes) {
                            skipped.push(format!("OptiFine: {e}"));
                        }
                    }
                    Ok(_) => skipped.push(
                        "OptiFine: download was not a JAR (the site may have returned HTML)".into(),
                    ),
                    Err(e) => skipped.push(format!("OptiFine: {e}")),
                },
                Err(e) => skipped.push(format!("OptiFine: {e}")),
            }
        }
    }
    skipped
}
