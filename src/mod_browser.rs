use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Modrinth,
    CurseForge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectType {
    Mod,
    Modpack,
    Resourcepack,
    Shaderpack,
}

impl ProjectType {
    pub fn label(self) -> String {
        match self {
            Self::Mod => crate::lang("mod.label.mods"),
            Self::Modpack => crate::lang("mod.label.modpacks"),
            Self::Resourcepack => crate::lang("mod.label.resourcepacks"),
            Self::Shaderpack => crate::lang("mod.label.shaderpacks"),
        }
    }

    pub fn singular(self) -> String {
        match self {
            Self::Mod => crate::lang("mod.noun.mod"),
            Self::Modpack => crate::lang("mod.noun.modpack"),
            Self::Resourcepack => crate::lang("mod.noun.resourcepack"),
            Self::Shaderpack => crate::lang("mod.noun.shaderpack"),
        }
    }

    fn modrinth_tag(self) -> &'static str {
        match self {
            Self::Mod => "mod",
            Self::Modpack => "modpack",
            Self::Resourcepack => "resourcepack",
            Self::Shaderpack => "shader",
        }
    }

    fn curseforge_class(self) -> &'static str {
        match self {
            Self::Mod => "6",
            Self::Modpack => "4471",
            Self::Resourcepack => "12",
            Self::Shaderpack => "6552",
        }
    }

    fn curseforge_page(self) -> &'static str {
        match self {
            Self::Mod => "mc-mods",
            Self::Modpack => "modpacks",
            Self::Resourcepack => "texture-packs",
            Self::Shaderpack => "customization",
        }
    }
}

impl std::fmt::Display for ProjectType {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&(*self).label())
    }
}

impl Source {
    pub fn label(self) -> String {
        match self {
            Self::Modrinth => crate::lang("provider.name.modrinth"),
            Self::CurseForge => crate::lang("provider.name.curseforge"),
        }
    }
}

impl std::fmt::Display for Source {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.label())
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
    pub downloaded_path: PathBuf,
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

const CURSEFORGE_PROXY: &str = "https://catstrolith.kattosaur.us/api/curseforge";

fn curseforge_proxy() -> String {
    std::env::var("CATSTROLITH_CURSEFORGE_PROXY")
        .ok()
        .map(|value| value.trim().trim_end_matches('/').to_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| CURSEFORGE_PROXY.to_owned())
}

async fn search_modrinth(
    client: &reqwest::Client,
    query: &str,
    game_version: &str,
    loader: &str,
    project_type: ProjectType,
) -> Result<Vec<Project>, String> {
    let mut facets = vec![vec![format!(
        "project_type:{}",
        project_type.modrinth_tag()
    )]];
    if !game_version.is_empty() {
        facets.push(vec![format!("versions:{game_version}")]);
    }
    if project_type == ProjectType::Mod {
        if let Some(loader) = modrinth_loader(loader) {
            facets.push(vec![format!("categories:{loader}")]);
        }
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
        .map_err(|error| {
            crate::langf(
                "error.provider.search_failed",
                &[("provider", "Modrinth"), ("error", &error.to_string())],
            )
        })?
        .error_for_status()
        .map_err(|error| {
            crate::langf(
                "error.provider.search_failed",
                &[("provider", "Modrinth"), ("error", &error.to_string())],
            )
        })?
        .json::<Value>()
        .await
        .map_err(|error| {
            crate::langf(
                "error.provider.invalid_search_data",
                &[("provider", "Modrinth"), ("error", &error.to_string())],
            )
        })?;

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
                    "https://modrinth.com/{}/{}",
                    project_type.modrinth_tag(),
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
    query: &str,
    game_version: &str,
    loader: &str,
    project_type: ProjectType,
) -> Result<Vec<Project>, String> {
    let mut request = client
        .get(format!("{}/v1/mods/search", curseforge_proxy()))
        .query(&[
            ("gameId", "432"),
            ("classId", project_type.curseforge_class()),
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
        .map_err(|error| {
            crate::langf(
                "error.provider.search_failed",
                &[("provider", "CurseForge"), ("error", &error.to_string())],
            )
        })?
        .error_for_status()
        .map_err(|error| {
            if error.status() == Some(reqwest::StatusCode::TOO_MANY_REQUESTS) {
                crate::lang("error.provider.busy")
            } else {
                crate::langf(
                    "error.provider.search_failed",
                    &[("provider", "CurseForge"), ("error", &error.to_string())],
                )
            }
        })?
        .json::<Value>()
        .await
        .map_err(|error| {
            crate::langf(
                "error.provider.invalid_search_data",
                &[("provider", "CurseForge"), ("error", &error.to_string())],
            )
        })?;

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
                    "https://www.curseforge.com/minecraft/{}/{}",
                    project_type.curseforge_page(),
                    hit["slug"].as_str().unwrap_or_default()
                ),
                icon_url: hit["logo"]["url"].as_str().map(str::to_owned),
                icon_bytes: None,
            })
        })
        .collect();
    Ok(projects)
}

pub async fn search(
    query: String,
    game_version: String,
    loader: String,
    project_type: ProjectType,
    source: Source,
) -> (Vec<Project>, String) {
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .user_agent(concat!("Catstrolith/", env!("CARGO_PKG_VERSION")))
        .build()
    {
        Ok(client) => client,
        Err(error) => {
            return (
                Vec::new(),
                crate::langf(
                    "error.mod.search_start_failed",
                    &[("error", &error.to_string())],
                ),
            );
        }
    };

    let (mut projects, error) = match source {
        Source::Modrinth => search_modrinth(&client, &query, &game_version, &loader, project_type)
            .await
            .map(|projects| (projects, String::new()))
            .unwrap_or_else(|error| (Vec::new(), error)),
        Source::CurseForge => {
            search_curseforge(&client, &query, &game_version, &loader, project_type)
                .await
                .map(|projects| (projects, String::new()))
                .unwrap_or_else(|error| (Vec::new(), error))
        }
    };
    load_project_icons(&mut projects).await;
    (projects, error)
}

async fn load_project_icons(projects: &mut [Project]) {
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
}

async fn response_json(request: reqwest::RequestBuilder, provider: &str) -> Result<Value, String> {
    request
        .send()
        .await
        .map_err(|error| {
            crate::langf(
                "error.provider.request_failed",
                &[("provider", provider), ("error", &error.to_string())],
            )
        })?
        .error_for_status()
        .map_err(|error| {
            crate::langf(
                "error.provider.request_failed",
                &[("provider", provider), ("error", &error.to_string())],
            )
        })?
        .json::<Value>()
        .await
        .map_err(|error| {
            crate::langf(
                "error.provider.invalid_data",
                &[("provider", provider), ("error", &error.to_string())],
            )
        })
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
            client.get(format!("{}/v1/mods/{id}", curseforge_proxy())),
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

pub type ProgressFn<'a> = &'a (dyn Fn(usize, usize, &str) + Send + Sync);

fn report_progress(progress: Option<ProgressFn<'_>>, step: usize, total: usize, label: &str) {
    if let Some(cb) = progress {
        cb(step, total.max(1), label);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectVersion {
    pub id: String,
    pub label: String,
    pub version_type: String,
    pub download_url: String,
    pub file_name: String,
    pub raw_dependencies: serde_json::Value,
}

impl std::fmt::Display for ProjectVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

pub async fn fetch_versions(
    project: Project,
    game_version: String,
    loader: String,
    project_type: ProjectType,
) -> Result<Vec<ProjectVersion>, String> {
    if loader == "Vanilla" && project_type == ProjectType::Mod {
        return Err(crate::lang("error.mod.needs_modded_instance"));
    }
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .user_agent(concat!("Catstrolith/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| error.to_string())?;

    match project.source {
        Source::Modrinth => {
            let mut request = client.get(format!(
                "https://api.modrinth.com/v2/project/{}/version",
                project.id
            ));
            if !game_version.is_empty() {
                request = request.query(&[(
                    "game_versions",
                    serde_json::to_string(&[game_version.as_str()])
                        .map_err(|error| error.to_string())?,
                )]);
            }
            let loader_tag = (project_type == ProjectType::Mod)
                .then(|| modrinth_loader(&loader))
                .flatten();
            if let Some(loader_tag) = loader_tag {
                request = request.query(&[(
                    "loaders",
                    serde_json::to_string(&[loader_tag]).map_err(|error| error.to_string())?,
                )]);
            }
            let versions = response_json(request, "Modrinth").await?;
            let mut result = Vec::new();
            for version in versions.as_array().into_iter().flatten() {
                if let Some(tag) = loader_tag {
                    if !modrinth_version_matches(version, &game_version, tag) {
                        continue;
                    }
                }
                let Some(files) = version["files"].as_array() else {
                    continue;
                };
                let Some(file) = files
                    .iter()
                    .find(|file| file["primary"].as_bool() == Some(true))
                    .or_else(|| files.first())
                else {
                    continue;
                };
                let Some(url) = file["url"].as_str().filter(|u| !u.is_empty()) else {
                    continue;
                };
                let Some(file_name) = file["filename"].as_str().filter(|f| !f.is_empty()) else {
                    continue;
                };
                let version_type = version["version_type"]
                    .as_str()
                    .unwrap_or("release")
                    .to_owned();
                let base_name = version["name"]
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| {
                        version["version_number"]
                            .as_str()
                            .filter(|s| !s.trim().is_empty())
                    })
                    .unwrap_or(file_name);
                let label = if version_type == "release" {
                    base_name.to_owned()
                } else {
                    format!("{base_name} ({version_type})")
                };
                result.push(ProjectVersion {
                    id: version["id"].as_str().unwrap_or(file_name).to_owned(),
                    label,
                    version_type,
                    download_url: url.to_owned(),
                    file_name: file_name.to_owned(),
                    raw_dependencies: version["dependencies"].clone(),
                });
            }
            result.sort_by_key(|v| v.version_type != "release");
            if result.is_empty() {
                return Err(crate::lang("error.provider.no_modrinth_file"));
            }
            Ok(result)
        }
        Source::CurseForge => {
            let mut request = client
                .get(format!(
                    "{}/v1/mods/{}/files",
                    curseforge_proxy(),
                    project.id
                ))
                .query(&[
                    ("gameVersion", game_version.as_str()),
                    ("pageSize", "50"),
                    ("index", "0"),
                ]);
            if project_type == ProjectType::Mod {
                if let Some(loader_type) = curseforge_loader(&loader) {
                    request = request.query(&[("modLoaderType", loader_type)]);
                }
            }
            let files = response_json(request, "CurseForge").await?;
            let mut entries: Vec<_> = files["data"]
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
                        && file["downloadUrl"].as_str().is_some_and(|u| !u.is_empty())
                })
                .collect();
            entries.sort_by(|a, b| {
                let a_rel = a["releaseType"].as_i64() == Some(1);
                let b_rel = b["releaseType"].as_i64() == Some(1);
                b_rel.cmp(&a_rel).then_with(|| {
                    b["fileDate"]
                        .as_str()
                        .unwrap_or_default()
                        .cmp(a["fileDate"].as_str().unwrap_or_default())
                })
            });
            let result: Vec<ProjectVersion> = entries
                .into_iter()
                .filter_map(|file| {
                    let url = file["downloadUrl"].as_str()?.to_owned();
                    let file_name = file["fileName"].as_str()?.to_owned();
                    let version_type = match file["releaseType"].as_i64() {
                        Some(1) => "release",
                        Some(2) => "beta",
                        Some(3) => "alpha",
                        _ => "release",
                    }
                    .to_owned();
                    let base_name = file["displayName"]
                        .as_str()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or(&file_name);
                    let label = if version_type == "release" {
                        base_name.to_owned()
                    } else {
                        format!("{base_name} ({version_type})")
                    };
                    Some(ProjectVersion {
                        id: file["id"]
                            .as_u64()
                            .map(|id| id.to_string())
                            .unwrap_or_else(|| file_name.clone()),
                        label,
                        version_type,
                        download_url: url,
                        file_name,
                        raw_dependencies: file["dependencies"].clone(),
                    })
                })
                .collect();
            if result.is_empty() {
                return Err(crate::lang("error.provider.no_curseforge_file"));
            }
            Ok(result)
        }
    }
}

pub async fn install_selected_version(
    project: Project,
    version: ProjectVersion,
    instance_name: String,
    target_dir: PathBuf,
    progress: Option<ProgressFn<'_>>,
) -> Result<InstallOutcome, String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .user_agent(concat!("Catstrolith/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| error.to_string())?;

    report_progress(progress, 10, 100, "Getting Mod Information");
    let dependencies = match project.source {
        Source::Modrinth => {
            report_progress(progress, 15, 100, "Getting Files From Modrinth");
            modrinth_dependencies(&client, version.raw_dependencies.as_array()).await
        }
        Source::CurseForge => {
            report_progress(progress, 15, 100, "Getting Files From CurseForge");
            curseforge_dependencies(&client, version.raw_dependencies.as_array()).await
        }
    };

    download_and_save(
        &client,
        &project,
        &instance_name,
        &target_dir,
        &version.download_url,
        &version.file_name,
        dependencies,
        progress,
    )
    .await
}

async fn download_and_save(
    client: &reqwest::Client,
    project: &Project,
    instance_name: &str,
    target_dir: &Path,
    download_url: &str,
    file_name: &str,
    dependencies: Vec<Project>,
    progress: Option<ProgressFn<'_>>,
) -> Result<InstallOutcome, String> {
    let url = reqwest::Url::parse(download_url).map_err(|error| error.to_string())?;
    if url.scheme() != "https" {
        return Err(crate::lang("error.download.insecure_url"));
    }
    report_progress(progress, 25, 100, "Downloading Mods");
    let mut response = client
        .get(url)
        .send()
        .await
        .map_err(|error| {
            crate::langf(
                "error.mod.download_failed",
                &[("project", &project.title), ("error", &error.to_string())],
            )
        })?
        .error_for_status()
        .map_err(|error| {
            crate::langf(
                "error.mod.download_failed",
                &[("project", &project.title), ("error", &error.to_string())],
            )
        })?;
    let total_bytes = response.content_length();
    let mut bytes = Vec::with_capacity(total_bytes.unwrap_or(0) as usize);
    while let Some(chunk) = response.chunk().await.map_err(|error| {
        crate::langf(
            "error.mod.read_failed",
            &[("project", &project.title), ("error", &error.to_string())],
        )
    })? {
        bytes.extend_from_slice(&chunk);
        if let Some(total) = total_bytes.filter(|&t| t > 0) {
            let pct = 25 + ((bytes.len() as u64 * 70) / total).min(70) as usize;
            report_progress(progress, pct, 100, "Downloading Mods");
        }
    }

    report_progress(progress, 96, 100, "Installing Mods");
    let file_name = safe_file_name(file_name);
    std::fs::create_dir_all(target_dir).map_err(|error| error.to_string())?;
    let destination = target_dir.join(&file_name);
    if destination.exists() {
        report_progress(progress, 100, 100, "Installing Mods");
        return Ok(InstallOutcome {
            message: crate::langf(
                "mod.status.already_installed",
                &[("project", &project.title), ("instance", instance_name)],
            ),
            dependencies,
            downloaded_path: destination,
        });
    }
    std::fs::write(&destination, bytes).map_err(|error| error.to_string())?;
    report_progress(progress, 100, 100, "Installing Mods");
    Ok(InstallOutcome {
        message: crate::langf(
            "mod.status.installed",
            &[("project", &project.title), ("instance", instance_name)],
        ),
        dependencies,
        downloaded_path: destination,
    })
}

pub async fn install(
    project: Project,
    instance_name: String,
    game_version: String,
    loader: String,
    target_dir: PathBuf,
    project_type: ProjectType,
) -> Result<InstallOutcome, String> {
    install_with_progress(
        project,
        instance_name,
        game_version,
        loader,
        target_dir,
        project_type,
        None,
    )
    .await
}

pub async fn install_with_progress(
    project: Project,
    instance_name: String,
    game_version: String,
    loader: String,
    target_dir: PathBuf,
    project_type: ProjectType,
    progress: Option<ProgressFn<'_>>,
) -> Result<InstallOutcome, String> {
    if loader == "Vanilla" && project_type == ProjectType::Mod {
        return Err(crate::lang("error.mod.needs_modded_instance"));
    }
    report_progress(progress, 5, 100, "Getting Mod Information");
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .user_agent(concat!("Catstrolith/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| error.to_string())?;

    let (download_url, file_name, mut dependencies) = match project.source {
        Source::Modrinth => {
            report_progress(progress, 15, 100, "Getting Files From Modrinth");
            let mut request = client.get(format!(
                "https://api.modrinth.com/v2/project/{}/version",
                project.id
            ));
            if !game_version.is_empty() {
                request = request.query(&[(
                    "game_versions",
                    serde_json::to_string(&[game_version.as_str()])
                        .map_err(|error| error.to_string())?,
                )]);
            }
            let loader_tag = (project_type == ProjectType::Mod)
                .then(|| modrinth_loader(&loader))
                .flatten();
            if let Some(loader_tag) = loader_tag {
                request = request.query(&[(
                    "loaders",
                    serde_json::to_string(&[loader_tag]).map_err(|error| error.to_string())?,
                )]);
            }
            let versions = response_json(request, "Modrinth").await?;
            let version = versions
                .as_array()
                .into_iter()
                .flatten()
                .find(|version| {
                    version["version_type"].as_str() == Some("release")
                        && (loader_tag.is_none()
                            || modrinth_version_matches(
                                version,
                                &game_version,
                                loader_tag.unwrap(),
                            ))
                })
                .or_else(|| {
                    versions.as_array().into_iter().flatten().find(|version| {
                        loader_tag.is_none()
                            || modrinth_version_matches(version, &game_version, loader_tag.unwrap())
                    })
                })
                .ok_or_else(|| crate::lang("error.provider.no_modrinth_file"))?;
            let files = version["files"]
                .as_array()
                .ok_or_else(|| crate::lang("error.provider.no_downloadable_file"))?;
            let file = files
                .iter()
                .find(|file| file["primary"].as_bool() == Some(true))
                .or_else(|| files.first())
                .ok_or_else(|| crate::lang("error.provider.no_downloadable_file"))?;
            let dependencies =
                modrinth_dependencies(&client, version["dependencies"].as_array()).await;
            (
                file["url"]
                    .as_str()
                    .ok_or_else(|| crate::lang("error.provider.no_download_url"))?
                    .to_owned(),
                file["filename"]
                    .as_str()
                    .ok_or_else(|| crate::lang("error.provider.no_filename"))?
                    .to_owned(),
                dependencies,
            )
        }
        Source::CurseForge => {
            report_progress(progress, 15, 100, "Getting Files From CurseForge");
            let mut request = client
                .get(format!(
                    "{}/v1/mods/{}/files",
                    curseforge_proxy(),
                    project.id
                ))
                .query(&[
                    ("gameVersion", game_version.as_str()),
                    ("pageSize", "50"),
                    ("index", "0"),
                ]);
            if project_type == ProjectType::Mod {
                if let Some(loader_type) = curseforge_loader(&loader) {
                    request = request.query(&[("modLoaderType", loader_type)]);
                }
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
                .ok_or_else(|| crate::lang("error.provider.no_curseforge_file"))?;
            let dependencies =
                curseforge_dependencies(&client, file["dependencies"].as_array()).await;
            (
                file["downloadUrl"]
                    .as_str()
                    .filter(|url| !url.is_empty())
                    .ok_or_else(|| crate::lang("error.provider.curseforge_api_blocked"))?
                    .to_owned(),
                file["fileName"]
                    .as_str()
                    .ok_or_else(|| crate::lang("error.provider.no_filename"))?
                    .to_owned(),
                dependencies,
            )
        }
    };

    load_project_icons(&mut dependencies).await;

    let url = reqwest::Url::parse(&download_url).map_err(|error| error.to_string())?;
    if url.scheme() != "https" {
        return Err(crate::lang("error.download.insecure_url"));
    }
    report_progress(progress, 25, 100, "Downloading Mods");
    let mut response = client
        .get(url.clone())
        .send()
        .await
        .map_err(|error| {
            crate::langf(
                "error.mod.download_failed",
                &[("project", &project.title), ("error", &error.to_string())],
            )
        })?
        .error_for_status()
        .map_err(|error| {
            crate::langf(
                "error.mod.download_failed",
                &[("project", &project.title), ("error", &error.to_string())],
            )
        })?;
    let total_bytes = response.content_length();
    let mut bytes = Vec::with_capacity(total_bytes.unwrap_or(0) as usize);
    while let Some(chunk) = response.chunk().await.map_err(|error| {
        crate::langf(
            "error.mod.read_failed",
            &[("project", &project.title), ("error", &error.to_string())],
        )
    })? {
        bytes.extend_from_slice(&chunk);
        if let Some(total) = total_bytes.filter(|&t| t > 0) {
            let pct = 25 + ((bytes.len() as u64 * 70) / total).min(70) as usize;
            report_progress(progress, pct, 100, "Downloading Mods");
        }
    }

    report_progress(progress, 96, 100, "Installing Mods");
    let file_name = safe_file_name(&file_name);
    std::fs::create_dir_all(&target_dir).map_err(|error| error.to_string())?;
    let destination = target_dir.join(&file_name);
    if destination.exists() {
        report_progress(progress, 100, 100, "Installing Mods");
        return Ok(InstallOutcome {
            message: crate::langf(
                "mod.status.already_installed",
                &[("project", &project.title), ("instance", &instance_name)],
            ),
            dependencies,
            downloaded_path: destination,
        });
    }
    std::fs::write(&destination, bytes).map_err(|error| error.to_string())?;
    report_progress(progress, 100, 100, "Installing Mods");
    Ok(InstallOutcome {
        message: crate::langf(
            "mod.status.installed",
            &[("project", &project.title), ("instance", &instance_name)],
        ),
        dependencies,
        downloaded_path: destination,
    })
}

fn safe_file_name(file_name: &str) -> String {
    let leaf = Path::new(file_name)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("download.jar");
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
    if Path::new(&safe).extension().is_some() {
        safe
    } else {
        format!("{safe}.jar")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proxy_endpoint_uses_server() {
        assert_eq!(
            CURSEFORGE_PROXY,
            "https://catstrolith.kattosaur.us/api/curseforge"
        );
        if std::env::var_os("CATSTROLITH_CURSEFORGE_PROXY").is_none() {
            assert_eq!(curseforge_proxy(), CURSEFORGE_PROXY);
        }
        assert!(CURSEFORGE_PROXY.starts_with("https://"));
    }
}
