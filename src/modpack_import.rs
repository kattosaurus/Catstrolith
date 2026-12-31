use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use zip::ZipArchive;

use crate::Instance;
use crate::instance_import;

pub type ProgressFn<'a> = &'a (dyn Fn(usize, usize, &str) + Send + Sync);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Mrpack,
    CurseForge,
}

impl ExportFormat {
    pub fn extension(self) -> &'static str {
        match self {
            ExportFormat::Mrpack => "mrpack",
            ExportFormat::CurseForge => "zip",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ExportFormat::Mrpack => "Modrinth (.mrpack)",
            ExportFormat::CurseForge => "CurseForge (.zip)",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ExportedModpack {
    pub output_path: PathBuf,
    pub file_count: usize,
}

fn report(progress: Option<ProgressFn<'_>>, step: usize, total: usize, label: &str) {
    if let Some(cb) = progress {
        cb(step, total.max(1), label);
    }
}

#[derive(Debug, Clone)]
pub struct ImportedModpack {
    pub instance: Instance,
    pub downloaded: usize,
    pub warnings: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct MrpackIndex {
    name: Option<String>,
    #[serde(default)]
    dependencies: std::collections::HashMap<String, String>,
    #[serde(default)]
    files: Vec<MrpackFile>,
}

#[derive(Debug, Deserialize)]
struct MrpackFile {
    path: String,
    #[serde(default)]
    hashes: MrpackHashes,
    #[serde(default)]
    downloads: Vec<String>,
    #[serde(default)]
    env: Option<MrpackEnv>,
}

#[derive(Debug, Default, Deserialize)]
struct MrpackHashes {
    sha1: Option<String>,
    sha512: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MrpackEnv {
    client: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CurseManifest {
    name: Option<String>,
    #[serde(default)]
    minecraft: CurseMinecraft,
    #[serde(default)]
    files: Vec<CurseFile>,
    overrides: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct CurseMinecraft {
    version: Option<String>,
    #[serde(default, rename = "modLoaders")]
    mod_loaders: Vec<CurseLoader>,
}

#[derive(Debug, Deserialize)]
struct CurseLoader {
    id: String,
    #[serde(default)]
    primary: bool,
}

#[derive(Debug, Deserialize)]
struct CurseFile {
    #[serde(rename = "projectID")]
    project_id: u64,
    #[serde(rename = "fileID")]
    file_id: u64,
    #[serde(default)]
    required: bool,
}

pub fn import_modpack(
    archive: &Path,
    existing_names: &[String],
    known_versions: &[String],
    target_dir: &Path,
) -> Result<ImportedModpack, String> {
    import_modpack_with_progress(archive, existing_names, known_versions, target_dir, None)
}

pub fn import_modpack_with_progress(
    archive: &Path,
    existing_names: &[String],
    known_versions: &[String],
    target_dir: &Path,
    progress: Option<ProgressFn<'_>>,
) -> Result<ImportedModpack, String> {
    report(progress, 0, 100, "Extracting Manifest");
    let file = std::fs::File::open(archive).map_err(|error| error.to_string())?;
    let mut zip = ZipArchive::new(file).map_err(|error| {
        format!(
            "{} is not a readable zip/mrpack archive: {error}",
            archive.display()
        )
    })?;

    let names: HashSet<String> = (0..zip.len())
        .filter_map(|index| {
            zip.by_index(index)
                .ok()
                .map(|entry| entry.name().to_string())
        })
        .collect();

    let used: HashSet<String> = existing_names
        .iter()
        .map(|name| name.to_lowercase())
        .collect();

    std::fs::create_dir_all(target_dir).map_err(|error| error.to_string())?;
    let staging = tempfile::tempdir_in(target_dir).map_err(|error| error.to_string())?;
    let stage = staging.path();

    let outcome = if names.contains("modrinth.index.json") {
        report(progress, 5, 100, "Generating Pack Version From Modrinth");
        import_mrpack(
            &mut zip,
            &names,
            &used,
            known_versions,
            stage,
            archive,
            progress,
        )
    } else if names.contains("manifest.json") {
        report(progress, 5, 100, "Generating Pack Version From CurseForge");
        let bytes = read_zip_file(&mut zip, "manifest.json")?;
        let manifest: CurseManifest = serde_json::from_slice(&bytes)
            .map_err(|error| format!("Invalid CurseForge manifest.json: {error}"))?;
        if manifest.minecraft.version.is_some() {
            import_curseforge(
                &mut zip,
                &names,
                manifest,
                &used,
                known_versions,
                stage,
                progress,
            )
        } else {
            import_generic(archive, &used, known_versions, stage, progress)
        }
    } else {
        import_generic(archive, &used, known_versions, stage, progress)
    };

    let imported = outcome?;
    report(progress, 98, 100, "Copying Overrides");
    let final_dir = target_dir.join(&imported.instance.name);
    std::fs::rename(stage.join(&imported.instance.name), &final_dir)
        .map_err(|error| error.to_string())?;
    report(progress, 100, 100, "Installing Mods");
    Ok(imported)
}

pub fn update_modpack(
    archive: &Path,
    instance_name: &str,
    known_versions: &[String],
    instances_dir: &Path,
) -> Result<ImportedModpack, String> {
    update_modpack_with_progress(archive, instance_name, known_versions, instances_dir, None)
}

pub fn update_modpack_with_progress(
    archive: &Path,
    instance_name: &str,
    known_versions: &[String],
    instances_dir: &Path,
    progress: Option<ProgressFn<'_>>,
) -> Result<ImportedModpack, String> {
    let target = instances_dir.join(instance_name);
    if !target.is_dir() {
        return Err(crate::langf(
            "error.instance.not_a_folder",
            &[("path", &target.display().to_string())],
        ));
    }

    let staging = tempfile::tempdir_in(instances_dir).map_err(|error| error.to_string())?;
    let mut imported =
        import_modpack_with_progress(archive, &[], known_versions, staging.path(), progress)?;
    let staged_instance = staging.path().join(&imported.instance.name);

    report(progress, 95, 100, "Copying Overrides");
    for directory in [
        "mods",
        "config",
        "defaultconfigs",
        "kubejs",
        "scripts",
        "resourcepacks",
        "shaderpacks",
        "datapacks",
        "patchouli_books",
    ] {
        let source = staged_instance.join(directory);
        let destination = target.join(directory);
        remove_path_if_exists(&destination)?;
        if source.is_dir() {
            std::fs::rename(&source, &destination).map_err(|error| error.to_string())?;
        }
    }

    copy_pack_files(&staged_instance, &target)?;
    imported.instance.name = instance_name.to_owned();
    imported.instance.imported = true;
    report(progress, 100, 100, "Installing Mods");
    Ok(imported)
}

fn remove_path_if_exists(path: &Path) -> Result<(), String> {
    if path.is_dir() {
        std::fs::remove_dir_all(path).map_err(|error| error.to_string())?;
    } else if path.exists() {
        std::fs::remove_file(path).map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn copy_pack_files(source: &Path, destination: &Path) -> Result<(), String> {
    for entry in std::fs::read_dir(source).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let name = entry.file_name();
        let name_text = name.to_string_lossy();
        if matches!(
            name_text.as_ref(),
            "mods"
                | "config"
                | "defaultconfigs"
                | "kubejs"
                | "scripts"
                | "resourcepacks"
                | "shaderpacks"
                | "datapacks"
                | "patchouli_books"
        ) {
            continue;
        }

        let source_path = entry.path();
        let destination_path = destination.join(&name);
        let file_type = entry.file_type().map_err(|error| error.to_string())?;
        if file_type.is_dir() {
            std::fs::create_dir_all(&destination_path).map_err(|error| error.to_string())?;
            copy_pack_files(&source_path, &destination_path)?;
        } else if file_type.is_file() {
            std::fs::copy(&source_path, &destination_path).map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

fn import_mrpack(
    zip: &mut ZipArchive<std::fs::File>,
    names: &HashSet<String>,
    used: &HashSet<String>,
    known_versions: &[String],
    target_dir: &Path,
    archive: &Path,
    progress: Option<ProgressFn<'_>>,
) -> Result<ImportedModpack, String> {
    let bytes = read_zip_file(zip, "modrinth.index.json")?;
    let index: MrpackIndex = serde_json::from_slice(&bytes)
        .map_err(|error| format!("Invalid modrinth.index.json: {error}"))?;

    let (version, loader, loader_version) = mrpack_metadata(&index, known_versions, archive);
    let Some(version) = version else {
        return Err("Could not determine the Minecraft version from this .mrpack.".into());
    };
    let name = instance_import::unique_name(
        &index.name.clone().unwrap_or_else(|| {
            archive
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        }),
        used,
    );
    let target = target_dir.join(&name);
    std::fs::create_dir_all(&target).map_err(|error| error.to_string())?;

    let mut warnings = Vec::new();
    let client = http_client()?;
    let mut downloaded = 0usize;
    let total_files = index.files.len().max(1);
    report(progress, 10, 100, "Calculating Files To Download");

    for (idx, entry) in index.files.iter().enumerate() {
        let pct = 10 + ((idx + 1) * 75) / total_files;
        report(progress, pct, 100, "Downloading Mods");
        if entry.env.as_ref().and_then(|env| env.client.as_deref()) == Some("unsupported") {
            continue;
        }
        let Some(relative) = safe_relative_path(&entry.path) else {
            warnings.push(format!("Skipped unsafe file path: {}", entry.path));
            continue;
        };
        let destination = target.join(relative);
        if destination.exists() {
            continue;
        }
        let mut last_error = "no download URLs listed".to_string();
        let mut ok = false;
        for url in &entry.downloads {
            match fetch_file(&client, url) {
                Ok(data) => {
                    if let Some(expected) = entry.hashes.sha512.as_deref() {
                        if !hash_matches(&ring::digest::SHA512, &data, expected) {
                            last_error = "SHA-512 checksum mismatch".into();
                            continue;
                        }
                    } else if let Some(expected) = entry.hashes.sha1.as_deref() {
                        if !hash_matches(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY, &data, expected) {
                            last_error = "SHA-1 checksum mismatch".into();
                            continue;
                        }
                    }
                    if let Err(error) = write_file_atomic(&destination, &data) {
                        return Err(error);
                    }
                    downloaded += 1;
                    ok = true;
                    break;
                }
                Err(error) => last_error = error,
            }
        }
        if !ok {
            warnings.push(format!("Could not download {}: {last_error}", entry.path));
        }
    }

    report(progress, 88, 100, "Copying Overrides");
    for prefix in ["overrides/", "client-overrides/"] {
        if names.iter().any(|entry| entry.starts_with(prefix)) {
            extract_prefixed(zip, prefix, &target, &mut warnings);
        }
    }
    report(progress, 95, 100, "Copying Image");
    import_icon(&target, &mut warnings);

    Ok(ImportedModpack {
        instance: Instance {
            name,
            version,
            loader,
            loader_version,
            imported: true,
        },
        downloaded,
        warnings,
    })
}

fn mrpack_metadata(
    index: &MrpackIndex,
    known_versions: &[String],
    archive: &Path,
) -> (Option<String>, String, String) {
    let version = index
        .dependencies
        .get("minecraft")
        .and_then(|v| instance_import::normalize_version(v, known_versions))
        .or_else(|| {
            instance_import::normalize_version(
                &archive.file_stem().unwrap_or_default().to_string_lossy(),
                known_versions,
            )
        });

    for (key, loader_name) in [
        ("neoforge", "NeoForge"),
        ("forge", "Forge"),
        ("fabric", "Fabric"),
        ("quilt", "Quilt"),
    ] {
        if let Some(loader_version) = index.dependencies.get(key) {
            let loader_version = if loader_version.is_empty() {
                "latest".into()
            } else {
                loader_version.clone()
            };
            return (version, loader_name.into(), loader_version);
        }
    }
    (version, "Vanilla".into(), "latest".into())
}

fn import_curseforge(
    zip: &mut ZipArchive<std::fs::File>,
    names: &HashSet<String>,
    manifest: CurseManifest,
    used: &HashSet<String>,
    known_versions: &[String],
    target_dir: &Path,
    progress: Option<ProgressFn<'_>>,
) -> Result<ImportedModpack, String> {
    let version = manifest
        .minecraft
        .version
        .as_deref()
        .and_then(|v| instance_import::normalize_version(v, known_versions));
    let Some(version) = version else {
        return Err("Could not determine the Minecraft version from this modpack manifest.".into());
    };

    let (loader, loader_version) = manifest
        .minecraft
        .mod_loaders
        .iter()
        .find(|entry| entry.primary)
        .or_else(|| manifest.minecraft.mod_loaders.first())
        .map(|entry| {
            let (loader_raw, explicit_version) = match entry.id.split_once('-') {
                Some((name, ver))
                    if !ver.is_empty() && ver.starts_with(|c: char| c.is_ascii_digit()) =>
                {
                    (name, ver.to_string())
                }
                _ => (entry.id.as_str(), "latest".to_string()),
            };
            let (loader, _) = instance_import::normalize_loader(loader_raw);
            (loader, explicit_version)
        })
        .unwrap_or_else(|| ("Vanilla".into(), "latest".into()));

    let name =
        instance_import::unique_name(manifest.name.as_deref().unwrap_or("Imported Modpack"), used);
    let target = target_dir.join(&name);
    std::fs::create_dir_all(&target).map_err(|error| error.to_string())?;

    let mut warnings = Vec::new();
    let prefix = format!(
        "{}/",
        manifest
            .overrides
            .as_deref()
            .unwrap_or("overrides")
            .trim_matches('/')
    );
    report(progress, 10, 100, "Copying Overrides");
    if names.iter().any(|entry| entry.starts_with(&prefix)) {
        extract_prefixed(zip, &prefix, &target, &mut warnings);
    }
    report(progress, 15, 100, "Copying Image");
    import_icon(&target, &mut warnings);

    let client = http_client()?;
    let mut downloaded = 0usize;
    let total_files = manifest.files.len().max(1);
    report(progress, 20, 100, "Calculating Files To Download");
    for (idx, file) in manifest.files.iter().enumerate() {
        let pct = 20 + ((idx + 1) * 75) / total_files;
        report(progress, pct, 100, "Downloading Mods");
        let url = format!(
            "https://www.curseforge.com/api/v1/mods/{}/files/{}/download",
            file.project_id, file.file_id
        );
        let fallback = format!("mod-{}-{}.jar", file.project_id, file.file_id);
        match fetch_named_file(&client, &url, &fallback) {
            Ok((filename, data)) => {
                let destination = target.join("mods").join(filename);
                if let Err(error) = write_file_atomic(&destination, &data) {
                    warnings.push(format!("Could not save mod {}: {error}", file.project_id));
                } else {
                    downloaded += 1;
                }
            }
            Err(error) => {
                if file.required {
                    warnings.push(format!(
                        "Could not download mod {} (file {}): {error}",
                        file.project_id, file.file_id
                    ));
                }
            }
        }
    }

    Ok(ImportedModpack {
        instance: Instance {
            name,
            version,
            loader,
            loader_version,
            imported: true,
        },
        downloaded,
        warnings,
    })
}

fn import_generic(
    archive: &Path,
    used: &HashSet<String>,
    known_versions: &[String],
    target_dir: &Path,
    progress: Option<ProgressFn<'_>>,
) -> Result<ImportedModpack, String> {
    report(progress, 15, 100, "Extracting Manifest");
    let temp = tempfile::tempdir().map_err(|error| error.to_string())?;
    let file = std::fs::File::open(archive).map_err(|error| error.to_string())?;
    let mut zip = ZipArchive::new(file).map_err(|error| error.to_string())?;
    let mut warnings = Vec::new();
    report(progress, 40, 100, "Copying Overrides");
    extract_all(&mut zip, temp.path(), &mut warnings);

    report(progress, 75, 100, "Installing Mods");
    let report_res =
        instance_import::import_from_folder(temp.path(), &[], known_versions, target_dir);
    let instance = report_res.imported.into_iter().next().ok_or_else(|| {
        format!(
            "No supported instance metadata found in {}. Expected modrinth.index.json, CurseForge manifest.json, or a launcher instance folder.",
            archive.display()
        )
    })?;
    let name = if used.contains(&instance.name.to_lowercase()) {
        instance_import::unique_name(&instance.name, used)
    } else {
        instance.name.clone()
    };
    if name != instance.name {
        let old = target_dir.join(&instance.name);
        let new = target_dir.join(&name);
        let _ = std::fs::rename(old, new);
    }
    Ok(ImportedModpack {
        instance: Instance { name, ..instance },
        downloaded: 0,
        warnings: report_res
            .warnings
            .into_iter()
            .chain(report_res.skipped)
            .chain(warnings)
            .collect(),
    })
}

fn http_client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .user_agent("Catstrolith")
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|error| error.to_string())
}

fn fetch_file(client: &reqwest::blocking::Client, url: &str) -> Result<Vec<u8>, String> {
    Ok(fetch_named_file(client, url, "file")?.1)
}

fn fetch_named_file(
    client: &reqwest::blocking::Client,
    url: &str,
    fallback: &str,
) -> Result<(String, Vec<u8>), String> {
    let response = client.get(url).send().map_err(|error| error.to_string())?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status()));
    }
    let header = response
        .headers()
        .get(reqwest::header::CONTENT_DISPOSITION)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let final_url = response.url().to_string();
    let bytes = response
        .bytes()
        .map_err(|error| error.to_string())?
        .to_vec();
    if bytes.starts_with(b"<!DOCTYPE") || bytes.starts_with(b"<html") {
        return Err("server returned an HTML page instead of the file".into());
    }
    let filename = filename_from(header.as_deref(), &final_url, fallback);
    Ok((filename, bytes))
}

fn filename_from(header: Option<&str>, url: &str, fallback: &str) -> String {
    if let Some(header) = header {
        for part in header.split(';') {
            let part = part.trim();
            let raw = part
                .strip_prefix("filename*=")
                .or_else(|| part.strip_prefix("filename="));
            if let Some(raw) = raw {
                let raw = raw.trim().trim_matches('"');
                let raw = raw.split("''").last().unwrap_or(raw);
                let name = sanitize_filename(raw.rsplit(['/', '\\']).next().unwrap_or(raw));
                if !name.is_empty() {
                    return name;
                }
            }
        }
    }
    let from_url = url
        .split('?')
        .next()
        .unwrap_or(url)
        .rsplit('/')
        .next()
        .unwrap_or("");
    let name = sanitize_filename(from_url);
    if name.ends_with(".jar") || name.ends_with(".zip") {
        return name;
    }
    fallback.to_string()
}

fn sanitize_filename(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric() || ". _-+".contains(*c))
        .collect()
}

fn hash_matches(alg: &'static ring::digest::Algorithm, data: &[u8], expected: &str) -> bool {
    let expected = expected.trim().to_ascii_lowercase();
    let actual = ring::digest::digest(alg, data);
    actual
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>()
        == expected
}

fn read_zip_file(zip: &mut ZipArchive<std::fs::File>, name: &str) -> Result<Vec<u8>, String> {
    let mut entry = zip
        .by_name(name)
        .map_err(|error| format!("Missing {name} in archive: {error}"))?;
    let mut bytes = Vec::with_capacity(entry.size() as usize);
    entry
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Could not read {name}: {error}"))?;
    Ok(bytes)
}

fn safe_relative_path(raw: &str) -> Option<PathBuf> {
    let normalized = raw.replace('\\', "/");
    let mut result = PathBuf::new();
    for component in Path::new(&normalized).components() {
        match component {
            Component::Normal(part) => result.push(part),
            Component::CurDir => {}
            _ => return None,
        }
    }
    if result.as_os_str().is_empty() {
        None
    } else {
        Some(result)
    }
}

fn extract_prefixed(
    zip: &mut ZipArchive<std::fs::File>,
    prefix: &str,
    target: &Path,
    warnings: &mut Vec<String>,
) {
    let entries: Vec<(usize, PathBuf, bool)> = (0..zip.len())
        .filter_map(|index| {
            let entry = zip.by_index(index).ok()?;
            let name = entry.name().to_string();
            let rest = name.strip_prefix(prefix)?;
            if rest.is_empty() {
                return None;
            }
            Some((index, safe_relative_path(rest)?, entry.is_dir()))
        })
        .collect();
    extract_entries(zip, entries, target, warnings);
}

fn extract_all(zip: &mut ZipArchive<std::fs::File>, target: &Path, warnings: &mut Vec<String>) {
    let entries: Vec<(usize, PathBuf, bool)> = (0..zip.len())
        .filter_map(|index| {
            let entry = zip.by_index(index).ok()?;
            let name = entry.name().to_string();
            if name.starts_with("__MACOSX/") {
                return None;
            }
            Some((index, safe_relative_path(&name)?, entry.is_dir()))
        })
        .collect();
    extract_entries(zip, entries, target, warnings);
}

fn extract_entries(
    zip: &mut ZipArchive<std::fs::File>,
    entries: Vec<(usize, PathBuf, bool)>,
    target: &Path,
    warnings: &mut Vec<String>,
) {
    for (index, relative, is_dir) in entries {
        let destination = target.join(relative);
        if is_dir {
            let _ = std::fs::create_dir_all(&destination);
            continue;
        }
        if let Err(error) = extract_entry(zip, index, &destination) {
            warnings.push(format!(
                "Could not extract {}: {error}",
                destination.display()
            ));
        }
    }
}

fn extract_entry(
    zip: &mut ZipArchive<std::fs::File>,
    index: usize,
    destination: &Path,
) -> Result<(), String> {
    let mut entry = zip.by_index(index).map_err(|error| error.to_string())?;
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let temp = destination.with_extension("part");
    {
        let mut writer = std::fs::File::create(&temp).map_err(|error| error.to_string())?;
        std::io::copy(&mut entry, &mut writer).map_err(|error| error.to_string())?;
        writer.flush().map_err(|error| error.to_string())?;
    }
    std::fs::rename(&temp, destination).map_err(|error| error.to_string())
}

fn write_file_atomic(destination: &Path, data: &[u8]) -> Result<(), String> {
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let temp = destination.with_extension("part");
    {
        let mut writer = std::fs::File::create(&temp).map_err(|error| error.to_string())?;
        writer.write_all(data).map_err(|error| error.to_string())?;
        writer.flush().map_err(|error| error.to_string())?;
    }
    std::fs::rename(&temp, destination).map_err(|error| error.to_string())
}

fn import_icon(target: &Path, warnings: &mut Vec<String>) {
    for name in ["instance.png", "icon.png"] {
        let path = target.join(name);
        if path.is_file() {
            let destination = target.join("instance.png");
            if path != destination {
                if let Err(error) = crate::convert_instance_icon(&path, &destination) {
                    warnings.push(format!("Could not import instance icon: {error}"));
                }
                let _ = std::fs::remove_file(&path);
            }
            break;
        }
    }
}

#[derive(Debug, Serialize)]
struct ExportMrpackIndex {
    #[serde(rename = "formatVersion")]
    format_version: u32,
    game: &'static str,
    #[serde(rename = "versionId")]
    version_id: &'static str,
    name: String,
    dependencies: std::collections::HashMap<String, String>,
    files: Vec<serde_json::Value>,
}

#[derive(Debug, Serialize)]
struct ExportCurseManifest {
    minecraft: ExportCurseMinecraft,
    #[serde(rename = "manifestType")]
    manifest_type: &'static str,
    #[serde(rename = "manifestVersion")]
    manifest_version: u32,
    name: String,
    version: &'static str,
    author: &'static str,
    files: Vec<serde_json::Value>,
    overrides: &'static str,
}

#[derive(Debug, Serialize)]
struct ExportCurseMinecraft {
    version: String,
    #[serde(rename = "modLoaders")]
    mod_loaders: Vec<ExportCurseLoader>,
}

#[derive(Debug, Serialize)]
struct ExportCurseLoader {
    id: String,
    primary: bool,
}

const EXPORT_SKIP_DIRS: &[&str] = &[
    "logs",
    "crash-reports",
    "saves",
    "screenshots",
    "cache",
    ".fabric",
    ".mixin.out",
    "tmp",
    "temp",
    "backups",
];

fn collect_export_files(
    root: &Path,
    current: &Path,
    out: &mut Vec<(PathBuf, String)>,
) -> Result<(), String> {
    if !current.is_dir() {
        return Ok(());
    }
    for entry in std::fs::read_dir(current).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let path = entry.path();
        let file_name = entry.file_name();
        let name = file_name.to_string_lossy();
        let file_type = entry.file_type().map_err(|error| error.to_string())?;
        if file_type.is_dir() {
            if current == root
                && EXPORT_SKIP_DIRS
                    .iter()
                    .any(|skip| skip.eq_ignore_ascii_case(&name))
            {
                continue;
            }
            collect_export_files(root, &path, out)?;
        } else if file_type.is_file() {
            if name.ends_with(".part")
                || name.eq_ignore_ascii_case("modrinth.index.json")
                || name.eq_ignore_ascii_case("manifest.json")
            {
                continue;
            }
            let rel = path
                .strip_prefix(root)
                .map_err(|error| error.to_string())?
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            out.push((path, rel));
        }
    }
    Ok(())
}

pub fn export_modpack_with_progress(
    instance: &Instance,
    instance_dir: &Path,
    output_path: &Path,
    format: ExportFormat,
    progress: Option<ProgressFn<'_>>,
) -> Result<ExportedModpack, String> {
    report(progress, 0, 100, "Exporting Instance. Please wait...");
    if !instance_dir.is_dir() {
        return Err(crate::langf(
            "error.instance.not_a_folder",
            &[("path", &instance_dir.display().to_string())],
        ));
    }

    let mut files = Vec::new();
    collect_export_files(instance_dir, instance_dir, &mut files)?;
    files.sort_by(|a, b| a.1.cmp(&b.1));

    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let temp_path = output_path.with_extension(format!("{}.part", format.extension()));
    let result = (|| -> Result<ExportedModpack, String> {
        let out_file = std::fs::File::create(&temp_path).map_err(|error| error.to_string())?;
        let mut zip = zip::ZipWriter::new(out_file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);

        let loader_lower = instance.loader.to_ascii_lowercase();
        let loader_version = if instance.loader_version.is_empty() {
            "latest".to_owned()
        } else {
            instance.loader_version.clone()
        };

        match format {
            ExportFormat::Mrpack => {
                let mut dependencies = std::collections::HashMap::new();
                dependencies.insert("minecraft".to_owned(), instance.version.clone());
                if matches!(
                    loader_lower.as_str(),
                    "fabric" | "forge" | "neoforge" | "quilt"
                ) {
                    dependencies.insert(loader_lower, loader_version);
                }
                let index = ExportMrpackIndex {
                    format_version: 1,
                    game: "minecraft",
                    version_id: "1.0.0",
                    name: instance.name.clone(),
                    dependencies,
                    files: Vec::new(),
                };
                let json = serde_json::to_vec_pretty(&index).map_err(|error| error.to_string())?;
                zip.start_file("modrinth.index.json", options)
                    .map_err(|error| error.to_string())?;
                zip.write_all(&json).map_err(|error| error.to_string())?;
            }
            ExportFormat::CurseForge => {
                let mut mod_loaders = Vec::new();
                if matches!(
                    loader_lower.as_str(),
                    "fabric" | "forge" | "neoforge" | "quilt"
                ) {
                    mod_loaders.push(ExportCurseLoader {
                        id: format!("{loader_lower}-{loader_version}"),
                        primary: true,
                    });
                }
                let manifest = ExportCurseManifest {
                    minecraft: ExportCurseMinecraft {
                        version: instance.version.clone(),
                        mod_loaders,
                    },
                    manifest_type: "minecraftModpack",
                    manifest_version: 1,
                    name: instance.name.clone(),
                    version: "1.0.0",
                    author: "",
                    files: Vec::new(),
                    overrides: "overrides",
                };
                let json =
                    serde_json::to_vec_pretty(&manifest).map_err(|error| error.to_string())?;
                zip.start_file("manifest.json", options)
                    .map_err(|error| error.to_string())?;
                zip.write_all(&json).map_err(|error| error.to_string())?;
            }
        }

        let total = files.len().max(1);
        for (idx, (path, rel)) in files.iter().enumerate() {
            let pct = 5 + ((idx + 1) * 90) / total;
            report(progress, pct, 100, "Exporting Instance. Please wait...");
            let entry_name = format!("overrides/{rel}");
            zip.start_file(entry_name, options)
                .map_err(|error| error.to_string())?;
            let mut src = std::fs::File::open(path).map_err(|error| error.to_string())?;
            std::io::copy(&mut src, &mut zip).map_err(|error| error.to_string())?;
        }

        zip.finish().map_err(|error| error.to_string())?;
        Ok(ExportedModpack {
            output_path: output_path.to_owned(),
            file_count: files.len(),
        })
    })();

    match result {
        Ok(exported) => {
            std::fs::rename(&temp_path, output_path).map_err(|error| error.to_string())?;
            report(progress, 100, 100, "Exporting Instance. Please wait...");
            Ok(exported)
        }
        Err(error) => {
            let _ = std::fs::remove_file(&temp_path);
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let file = std::fs::File::create(path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, data) in entries {
            zip.start_file(*name, options).unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn parses_mrpack_metadata_and_rejects_unsafe_paths() {
        let dir = tempfile::tempdir().unwrap();
        let pack = dir.path().join("My Pack.mrpack");
        let index = r#"{
            "formatVersion": 1,
            "game": "minecraft",
            "name": "My Modpack",
            "dependencies": {"minecraft": "1.20.1", "forge": "47.4.28"},
            "files": []
        }"#;
        make_zip(&pack, &[("modrinth.index.json", index.as_bytes())]);
        let file = std::fs::File::open(&pack).unwrap();
        let mut zip = ZipArchive::new(file).unwrap();
        let bytes = read_zip_file(&mut zip, "modrinth.index.json").unwrap();
        let index: MrpackIndex = serde_json::from_slice(&bytes).unwrap();
        let (version, loader, loader_version) = mrpack_metadata(&index, &["1.20.1".into()], &pack);
        assert_eq!(version.as_deref(), Some("1.20.1"));
        assert_eq!(loader, "Forge");
        assert_eq!(loader_version, "47.4.28");

        assert_eq!(
            safe_relative_path("mods/a.jar"),
            Some(PathBuf::from("mods/a.jar"))
        );
        assert_eq!(safe_relative_path("..\\evil.jar"), None);
        assert_eq!(safe_relative_path("/etc/passwd"), None);
        assert_eq!(safe_relative_path("C:/evil.jar"), None);
        assert_eq!(
            filename_from(
                Some("attachment; filename=\"foo-1.20.1.jar\""),
                "",
                "fallback.jar"
            ),
            "foo-1.20.1.jar"
        );
    }

    #[test]
    fn imports_mrpack_overrides_and_verifies_hashes() {
        let dir = tempfile::tempdir().unwrap();
        let pack = dir.path().join("Changed Vanilla 1.20.1.mrpack");
        let index = r#"{
            "formatVersion": 1,
            "game": "minecraft",
            "name": "Changed Vanilla 1.20.1",
            "dependencies": {"minecraft": "1.20.1", "forge": "47.4.28"},
            "files": [
                {"path": "mods/server-only.jar", "hashes": {}, "downloads": [], "env": {"client": "unsupported"}}
            ]
        }"#;
        make_zip(
            &pack,
            &[
                ("modrinth.index.json", index.as_bytes()),
                ("overrides/options.txt", b"gamma:1.0"),
                ("overrides/mods/bundled.jar", b"jar"),
            ],
        );
        let target = dir.path().join("instances");
        let outcome = import_modpack(&pack, &[], &["1.20.1".into()], &target).unwrap();
        assert_eq!(outcome.instance.name, "Changed Vanilla 1 20 1");
        assert_eq!(outcome.instance.version, "1.20.1");
        assert_eq!(outcome.instance.loader, "Forge");
        assert_eq!(outcome.instance.loader_version, "47.4.28");
        assert_eq!(outcome.downloaded, 0);
        assert!(outcome.warnings.is_empty());
        assert_eq!(
            std::fs::read_to_string(target.join("Changed Vanilla 1 20 1/options.txt")).unwrap(),
            "gamma:1.0"
        );
        assert!(
            target
                .join("Changed Vanilla 1 20 1/mods/bundled.jar")
                .is_file()
        );
        assert!(
            !target
                .join("Changed Vanilla 1 20 1/modrinth.index.json")
                .exists()
        );

        let digest = ring::digest::digest(&ring::digest::SHA512, b"hello");
        let hex: String = digest.as_ref().iter().map(|b| format!("{b:02x}")).collect();
        assert!(hash_matches(
            &ring::digest::SHA512,
            b"hello",
            &hex.to_uppercase()
        ));
        assert!(!hash_matches(&ring::digest::SHA512, b"world", &hex));
    }

    #[test]
    fn imports_curseforge_zip_overrides_and_metadata() {
        let dir = tempfile::tempdir().unwrap();
        let pack = dir.path().join("Katto.zip");
        let manifest = r#"{
            "name": "Katto's Pack",
            "minecraft": {"version": "1.20.1", "modLoaders": [{"id": "forge-47.4.28", "primary": true}]},
            "files": [],
            "overrides": "overrides"
        }"#;
        make_zip(
            &pack,
            &[
                ("manifest.json", manifest.as_bytes()),
                ("overrides/options.txt", b"gamma:1.0"),
                ("overrides/config/custom.cfg", b"enabled=true"),
            ],
        );
        let target = dir.path().join("instances");
        let outcome = import_modpack(&pack, &[], &["1.20.1".into()], &target).unwrap();
        assert_eq!(outcome.instance.name, "Katto s Pack");
        assert_eq!(outcome.instance.version, "1.20.1");
        assert_eq!(outcome.instance.loader, "Forge");
        assert_eq!(outcome.instance.loader_version, "47.4.28");
        assert_eq!(
            std::fs::read_to_string(target.join("Katto s Pack/options.txt")).unwrap(),
            "gamma:1.0"
        );
        assert_eq!(
            std::fs::read_to_string(target.join("Katto s Pack/config/custom.cfg")).unwrap(),
            "enabled=true"
        );
        assert!(!target.join("Katto s Pack/manifest.json").exists());
        assert!(outcome.warnings.is_empty());
    }

    #[test]
    fn exports_and_reimports_mrpack_and_curseforge_zip() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("source_instance");
        std::fs::create_dir_all(src.join("mods")).unwrap();
        std::fs::create_dir_all(src.join("config")).unwrap();
        std::fs::create_dir_all(src.join("logs")).unwrap();
        std::fs::write(src.join("mods/example.jar"), b"mod-bytes").unwrap();
        std::fs::write(src.join("config/test.cfg"), b"k=v").unwrap();
        std::fs::write(src.join("options.txt"), b"gamma:1.0").unwrap();
        std::fs::write(src.join("logs/latest.log"), b"ignored").unwrap();

        let instance = Instance {
            name: "My Export Pack".into(),
            version: "1.20.1".into(),
            loader: "Fabric".into(),
            loader_version: "0.16.0".into(),
            imported: false,
        };

        let mrpack = dir.path().join("pack.mrpack");
        let exp_mr =
            export_modpack_with_progress(&instance, &src, &mrpack, ExportFormat::Mrpack, None)
                .unwrap();
        assert_eq!(exp_mr.file_count, 3);
        let imp_mr =
            import_modpack(&mrpack, &[], &["1.20.1".into()], &dir.path().join("re_mr")).unwrap();
        assert_eq!(imp_mr.instance.version, "1.20.1");
        assert_eq!(imp_mr.instance.loader, "Fabric");
        assert_eq!(imp_mr.instance.loader_version, "0.16.0");
        assert!(
            dir.path()
                .join("re_mr/My Export Pack/mods/example.jar")
                .is_file()
        );
        assert!(
            !dir.path()
                .join("re_mr/My Export Pack/logs/latest.log")
                .exists()
        );

        let cf_zip = dir.path().join("pack.zip");
        let exp_cf =
            export_modpack_with_progress(&instance, &src, &cf_zip, ExportFormat::CurseForge, None)
                .unwrap();
        assert_eq!(exp_cf.file_count, 3);
        let imp_cf =
            import_modpack(&cf_zip, &[], &["1.20.1".into()], &dir.path().join("re_cf")).unwrap();
        assert_eq!(imp_cf.instance.version, "1.20.1");
        assert_eq!(imp_cf.instance.loader, "Fabric");
        assert_eq!(imp_cf.instance.loader_version, "0.16.0");
        assert!(
            dir.path()
                .join("re_cf/My Export Pack/config/test.cfg")
                .is_file()
        );
    }
}
