use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Modrinth,
    CurseForge,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Self::Modrinth => "Modrinth",
            Self::CurseForge => "CurseForge",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Project {
    pub source: Source,
    pub id: String,
    pub title: String,
    pub author: String,
    pub description: String,
    pub downloads: u64,
    pub page_url: String,
    pub icon_url: Option<String>,
    pub icon_bytes: Option<Vec<u8>>,
}

#[derive(Debug, Clone)]
pub struct InstallOutcome {
    pub message: String,
    pub dependencies: Vec<Project>,
}

fn modrinth_loader(loader: &str) -> Option<&'static str> {
    match loader {
        "Fabric" => Some("fabric"),
        "Forge" => Some("forge"),
        "NeoForge" => Some("neoforge"),
        "Quilt" => Some("quilt"),
        _ => None,
    }
}

fn curseforge_loader(loader: &str) -> Option<&'static str> {
    match loader {
        "Forge" => Some("1"),
        "Fabric" => Some("4"),
        "Quilt" => Some("5"),
        "NeoForge" => Some("6"),
        _ => None,
    }
}

fn modrinth_version_matches(version: &Value, game_version: &str, loader: &str) -> bool {
    version["game_versions"].as_array().is_some_and(|versions| {
        versions
            .iter()
            .any(|value| value.as_str() == Some(game_version))
    }) && version["loaders"]
        .as_array()
        .is_some_and(|loaders| loaders.iter().any(|value| value.as_str() == Some(loader)))
}

fn api_key() -> Option<String> {
    if let Ok(key) = std::env::var("CURSEFORGE_API_KEY") {
        let key = key
            .trim()
            .trim_matches(|character| character == '"' || character == '\'')
            .trim();
        if !key.is_empty() {
            return Some(key.to_owned());
        }
    }

    let mut candidates = Vec::new();
    if let Ok(current_dir) = std::env::current_dir() {
        candidates.extend(
            current_dir
                .ancestors()
                .take(4)
                .map(|path| path.join(".env")),
        );
    }
    if let Ok(executable) = std::env::current_exe() {
        if let Some(parent) = executable.parent() {
            candidates.extend(parent.ancestors().take(4).map(|path| path.join(".env")));
        }
    }

    for path in candidates {
        let Ok(contents) = std::fs::read_to_string(path) else {
            continue;
        };
        for line in contents.lines() {
            let Some((name, value)) = line.trim().split_once('=') else {
                continue;
            };
            if name.trim() == "CURSEFORGE_API_KEY" {
                let key = value
                    .trim()
                    .trim_matches(|character| character == '"' || character == '\'')
                    .trim();
                if !key.is_empty() {
                    return Some(key.to_owned());
                }
            }
        }
    }
    None
}

async fn search_modrinth(
    client: &reqwest::Client,
    query: &str,
    game_version: &str,
    loader: &str,
) -> Result<Vec<Project>, String> {
    let mut facets = vec![vec!["project_type:mod".to_owned()]];
    if !game_version.is_empty() {
        facets.push(vec![format!("versions:{game_version}")]);
    }
    if let Some(loader) = modrinth_loader(loader) {
        facets.push(vec![format!("categories:{loader}")]);
    }
    let facets = serde_json::to_string(&facets).map_err(|error| error.to_string())?;
    let response = client
        .get("https://api.modrinth.com/v2/search")
        .query(&[
            ("query", query),
            ("limit", "30"),
            ("facets", facets.as_str()),
        ])
        .send()
        .await
        .map_err(|error| format!("Modrinth search failed: {error}"))?
        .error_for_status()
        .map_err(|error| format!("Modrinth search failed: {error}"))?
        .json::<Value>()
        .await
        .map_err(|error| format!("Modrinth returned invalid search data: {error}"))?;

    let projects = response["hits"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|hit| {
            Some(Project {
                source: Source::Modrinth,
                id: hit["project_id"].as_str()?.to_owned(),
                title: hit["title"].as_str()?.to_owned(),
                author: hit["author"]
                    .as_str()
                    .unwrap_or("Unknown author")
                    .to_owned(),
                description: hit["description"].as_str().unwrap_or_default().to_owned(),
                downloads: hit["downloads"].as_u64().unwrap_or_default(),
                page_url: format!(
                    "https://modrinth.com/mod/{}",
                    hit["slug"]
                        .as_str()
                        .unwrap_or_else(|| hit["project_id"].as_str().unwrap_or_default())
                ),
                icon_url: hit["icon_url"].as_str().map(str::to_owned),
                icon_bytes: None,
            })
        })
        .collect();
    Ok(projects)
}

async fn search_curseforge(
    client: &reqwest::Client,
    key: &str,
    query: &str,
    game_version: &str,
    loader: &str,
) -> Result<Vec<Project>, String> {
    let mut request = client
        .get("https://api.curseforge.com/v1/mods/search")
        .header("x-api-key", key)
        .query(&[
            ("gameId", "432"),
            ("classId", "6"),
            ("searchFilter", query),
            ("sortField", "2"),
            ("sortOrder", "desc"),
            ("pageSize", "30"),
            ("index", "0"),
        ]);
    if !game_version.is_empty() {
        request = request.query(&[("gameVersion", game_version)]);
    }
    if let Some(loader) = curseforge_loader(loader) {
        request = request.query(&[("modLoaderType", loader)]);
    }
    let response = request
        .send()
        .await
        .map_err(|error| format!("CurseForge search failed: {error}"))?
        .error_for_status()
        .map_err(|error| format!("CurseForge search failed: {error}"))?
        .json::<Value>()
        .await
        .map_err(|error| format!("CurseForge returned invalid search data: {error}"))?;

    let projects = response["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|hit| {
            let author = hit["authors"]
                .as_array()
                .and_then(|authors| authors.first())
                .and_then(|author| author["name"].as_str())
                .unwrap_or("Unknown author");
            Some(Project {
                source: Source::CurseForge,
                id: hit["id"].as_u64()?.to_string(),
                title: hit["name"].as_str()?.to_owned(),
                author: author.to_owned(),
                description: hit["summary"].as_str().unwrap_or_default().to_owned(),
                downloads: hit["downloadCount"].as_u64().unwrap_or_default(),
                page_url: format!(
                    "https://www.curseforge.com/minecraft/mc-mods/{}",
                    hit["slug"].as_str().unwrap_or_default()
                ),
                icon_url: hit["logo"]["url"].as_str().map(str::to_owned),
                icon_bytes: None,
            })
        })
        .collect();
    Ok(projects)
}

pub async fn search(query: String, game_version: String, loader: String) -> (Vec<Project>, String) {
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .user_agent(concat!("Catstrolith/", env!("CARGO_PKG_VERSION")))
        .build()
    {
        Ok(client) => client,
        Err(error) => return (Vec::new(), format!("Could not start mod search: {error}")),
    };

    let curseforge_key = api_key();
    let (modrinth, curseforge) = iced::futures::future::join(
        search_modrinth(&client, &query, &game_version, &loader),
        async {
            match curseforge_key {
                Some(key) => {
                    search_curseforge(&client, &key, &query, &game_version, &loader).await
                }
                None => Err("CurseForge is unavailable: CURSEFORGE_API_KEY was not found in the environment or .env file.".into()),
            }
        },
    )
    .await;

    let mut projects = Vec::new();
    let mut errors = Vec::new();
    match modrinth {
        Ok(found) => projects.extend(found),
        Err(error) => errors.push(error),
    }
    match curseforge {
        Ok(found) => projects.extend(found),
        Err(error) => errors.push(error),
    }
    let icon_client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(6))
        .build()
        .ok();
    let icon_results = iced::futures::future::join_all(projects.iter().map(|project| async {
        let client = icon_client.as_ref()?;
        let url = reqwest::Url::parse(project.icon_url.as_deref()?).ok()?;
        let host = url.host_str()?;
        if url.scheme() != "https"
            || !(host == "cdn.modrinth.com"
                || host == "forgecdn.net"
                || host.ends_with(".forgecdn.net"))
        {
            return None;
        }
        let response = client.get(url).send().await.ok()?.error_for_status().ok()?;
        if response
            .content_length()
            .is_some_and(|length| length > 4 * 1024 * 1024)
        {
            return None;
        }
        let bytes = response.bytes().await.ok()?;
        (bytes.len() <= 4 * 1024 * 1024).then(|| bytes.to_vec())
    }))
    .await;
    for (project, icon_bytes) in projects.iter_mut().zip(icon_results) {
        project.icon_bytes = icon_bytes;
    }
    (projects, errors.join("  "))
}

async fn response_json(request: reqwest::RequestBuilder, provider: &str) -> Result<Value, String> {
    request
        .send()
        .await
        .map_err(|error| format!("{provider} request failed: {error}"))?
        .error_for_status()
        .map_err(|error| format!("{provider} request failed: {error}"))?
        .json::<Value>()
        .await
        .map_err(|error| format!("{provider} returned invalid data: {error}"))
}

async fn modrinth_dependencies(
    client: &reqwest::Client,
    dependency_list: Option<&Vec<Value>>,
) -> Vec<Project> {
    let mut project_ids = HashSet::new();
    for dependency in dependency_list.into_iter().flatten() {
        if dependency["dependency_type"].as_str() != Some("required") {
            continue;
        }
        if let Some(project_id) = dependency["project_id"].as_str() {
            project_ids.insert(project_id.to_owned());
        } else if let Some(version_id) = dependency["version_id"].as_str() {
            if let Ok(version) = response_json(
                client.get(format!("https://api.modrinth.com/v2/version/{version_id}")),
                "Modrinth",
            )
            .await
            {
                if let Some(project_id) = version["project_id"].as_str() {
                    project_ids.insert(project_id.to_owned());
                }
            }
        }
    }

    let mut projects = Vec::new();
    for id in project_ids {
        let Ok(project) = response_json(
            client.get(format!("https://api.modrinth.com/v2/project/{id}")),
            "Modrinth",
        )
        .await
        else {
            continue;
        };
        projects.push(Project {
            source: Source::Modrinth,
            id: id.clone(),
            title: project["title"].as_str().unwrap_or(&id).to_owned(),
            author: project["team"].as_str().unwrap_or("Modrinth").to_owned(),
            description: project["description"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            downloads: project["downloads"].as_u64().unwrap_or_default(),
            page_url: format!(
                "https://modrinth.com/mod/{}",
                project["slug"].as_str().unwrap_or(&id)
            ),
            icon_url: project["icon_url"].as_str().map(str::to_owned),
            icon_bytes: None,
        });
    }
    projects
}

async fn curseforge_dependencies(
    client: &reqwest::Client,
    key: &str,
    dependency_list: Option<&Vec<Value>>,
) -> Vec<Project> {
    let ids = dependency_list
        .into_iter()
        .flatten()
        .filter(|dependency| dependency["relationType"].as_u64() == Some(3))
        .filter_map(|dependency| dependency["modId"].as_u64())
        .collect::<HashSet<_>>();

    let mut projects = Vec::new();
    for id in ids {
        let Ok(response) = response_json(
            client
                .get(format!("https://api.curseforge.com/v1/mods/{id}"))
                .header("x-api-key", key),
            "CurseForge",
        )
        .await
        else {
            continue;
        };
        let project = &response["data"];
        let author = project["authors"]
            .as_array()
            .and_then(|authors| authors.first())
            .and_then(|author| author["name"].as_str())
            .unwrap_or("CurseForge");
        projects.push(Project {
            source: Source::CurseForge,
            id: id.to_string(),
            title: project["name"]
                .as_str()
                .unwrap_or("CurseForge mod")
                .to_owned(),
            author: author.to_owned(),
            description: project["summary"].as_str().unwrap_or_default().to_owned(),
            downloads: project["downloadCount"].as_u64().unwrap_or_default(),
            page_url: format!(
                "https://www.curseforge.com/minecraft/mc-mods/{}",
                project["slug"].as_str().unwrap_or_default()
            ),
            icon_url: project["logo"]["url"].as_str().map(str::to_owned),
            icon_bytes: None,
        });
    }
    projects
}

pub async fn install(
    project: Project,
    instance_name: String,
    game_version: String,
    loader: String,
    mods_dir: PathBuf,
) -> Result<InstallOutcome, String> {
    if loader == "Vanilla" {
        return Err("Mods need a Fabric, Forge, NeoForge, or Quilt instance.".into());
    }
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .user_agent(concat!("Catstrolith/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| error.to_string())?;

    let (download_url, file_name, download_key, dependencies) = match project.source {
        Source::Modrinth => {
            let loader_tag = modrinth_loader(&loader)
                .ok_or_else(|| format!("Unsupported mod loader: {loader}"))?;
            let versions = response_json(
                client
                    .get(format!(
                        "https://api.modrinth.com/v2/project/{}/version",
                        project.id
                    ))
                    .query(&[
                        (
                            "game_versions",
                            serde_json::to_string(&[game_version.as_str()])
                                .map_err(|error| error.to_string())?,
                        ),
                        (
                            "loaders",
                            serde_json::to_string(&[loader_tag])
                                .map_err(|error| error.to_string())?,
                        ),
                    ]),
                "Modrinth",
            )
            .await?;
            let version = versions
                .as_array()
                .into_iter()
                .flatten()
                .find(|version| {
                    version["version_type"].as_str() == Some("release")
                        && modrinth_version_matches(version, &game_version, loader_tag)
                })
                .or_else(|| {
                    versions.as_array().into_iter().flatten().find(|version| {
                        modrinth_version_matches(version, &game_version, loader_tag)
                    })
                })
                .ok_or_else(|| {
                    "No compatible Modrinth file was found for this instance.".to_owned()
                })?;
            let files = version["files"]
                .as_array()
                .ok_or_else(|| "Modrinth did not provide a downloadable file.".to_owned())?;
            let file = files
                .iter()
                .find(|file| file["primary"].as_bool() == Some(true))
                .or_else(|| files.first())
                .ok_or_else(|| "Modrinth did not provide a downloadable file.".to_owned())?;
            let dependencies =
                modrinth_dependencies(&client, version["dependencies"].as_array()).await;
            (
                file["url"]
                    .as_str()
                    .ok_or_else(|| "Modrinth did not provide a download URL.".to_owned())?
                    .to_owned(),
                file["filename"]
                    .as_str()
                    .ok_or_else(|| "Modrinth did not provide a file name.".to_owned())?
                    .to_owned(),
                None,
                dependencies,
            )
        }
        Source::CurseForge => {
            let key = api_key().ok_or_else(|| {
                "CurseForge is unavailable: CURSEFORGE_API_KEY was not found in the environment or .env file.".to_owned()
            })?;
            let mut request = client
                .get(format!(
                    "https://api.curseforge.com/v1/mods/{}/files",
                    project.id
                ))
                .header("x-api-key", &key)
                .query(&[
                    ("gameVersion", game_version.as_str()),
                    ("pageSize", "50"),
                    ("index", "0"),
                ]);
            if let Some(loader_type) = curseforge_loader(&loader) {
                request = request.query(&[("modLoaderType", loader_type)]);
            }
            let files = response_json(request, "CurseForge").await?;
            let file = files["data"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|file| {
                    file["isAvailable"].as_bool() != Some(false)
                        && file["gameVersions"].as_array().is_some_and(|versions| {
                            versions
                                .iter()
                                .any(|v| v.as_str() == Some(game_version.as_str()))
                        })
                })
                .max_by_key(|file| {
                    (
                        file["releaseType"].as_i64() == Some(1),
                        file["fileDate"].as_str().unwrap_or_default(),
                    )
                })
                .ok_or_else(|| {
                    "No compatible CurseForge file was found for this instance.".to_owned()
                })?;
            let dependencies =
                curseforge_dependencies(&client, &key, file["dependencies"].as_array()).await;
            (
                file["downloadUrl"]
                    .as_str()
                    .filter(|url| !url.is_empty())
                    .ok_or_else(|| {
                        "CurseForge does not allow this file to be downloaded through the API."
                            .to_owned()
                    })?
                    .to_owned(),
                file["fileName"]
                    .as_str()
                    .ok_or_else(|| "CurseForge did not provide a file name.".to_owned())?
                    .to_owned(),
                Some(key),
                dependencies,
            )
        }
    };

    let url = reqwest::Url::parse(&download_url).map_err(|error| error.to_string())?;
    if url.scheme() != "https" {
        return Err("The provider returned an insecure download URL.".into());
    }
    let mut request = client.get(url.clone());
    if let Some(key) = download_key.as_deref() {
        if url
            .host_str()
            .is_some_and(|host| host == "edge.forgecdn.net")
        {
            request = request.header("x-api-key", key);
        }
    }
    let bytes = request
        .send()
        .await
        .map_err(|error| format!("Could not download {}: {error}", project.title))?
        .error_for_status()
        .map_err(|error| format!("Could not download {}: {error}", project.title))?
        .bytes()
        .await
        .map_err(|error| format!("Could not read {}: {error}", project.title))?;

    let file_name = safe_jar_file_name(&file_name);
    std::fs::create_dir_all(&mods_dir).map_err(|error| error.to_string())?;
    let destination = mods_dir.join(&file_name);
    if destination.exists() {
        return Ok(InstallOutcome {
            message: format!("{} is already installed in {instance_name}.", project.title),
            dependencies,
        });
    }
    std::fs::write(&destination, bytes).map_err(|error| error.to_string())?;
    Ok(InstallOutcome {
        message: format!("Installed {} in {instance_name}.", project.title),
        dependencies,
    })
}

fn safe_jar_file_name(file_name: &str) -> String {
    let leaf = Path::new(file_name)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("mod.jar");
    let safe: String = leaf
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-' | '+') {
                character
            } else {
                '_'
            }
        })
        .collect();
    if safe.to_ascii_lowercase().ends_with(".jar") {
        safe
    } else {
        format!("{safe}.jar")
    }
}
