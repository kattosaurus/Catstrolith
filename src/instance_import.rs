use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::Instance;

#[derive(Debug, Clone)]
struct Discovered {
    name: String,
    version: String,
    loader: String,
    loader_version: String,
    game_dir: PathBuf,
    extra_dir: Option<PathBuf>,
    icon: Option<PathBuf>,
}

#[derive(Debug, Clone, Default)]
pub struct ImportReport {
    pub launcher: String,
    pub imported: Vec<Instance>,
    pub skipped: Vec<String>,
    pub warnings: Vec<String>,
}

const SKIP_ENTRIES: &[&str] = &[
    "instance.json",
    "minecraftinstance.json",
    "mmc-pack.json",
    "instance.cfg",
    "modrinth.index.json",
    "profile.json",
    "modpack.json",
    "launcher_profiles.json",
    "launcher_profiles_microsoft_store.json",
    "versions",
    "libraries",
    "assets",
    "logs",
    "crash-reports",
    "backups",
    "staging",
    "webcache2",
    "downloads",
    "jarmods",
    "debug",
    "patches",
    "icons",
    "natives",
    "native",
    "icon.png",
    ".fabric",
    ".forge",
    ".neoforge",
    ".quilt",
    "Thumbs.db",
    ".DS_Store",
];

pub fn import_from_folder(
    root: &Path,
    existing_names: &[String],
    known_versions: &[String],
    target_dir: &Path,
) -> ImportReport {
    let mut report = ImportReport::default();
    if !root.is_dir() {
        report
            .skipped
            .push(format!("{} is not a folder.", root.display()));
        return report;
    }

    let (launcher, discovered, mut skipped) = scan(root, known_versions);
    report.launcher = launcher;
    report.skipped.append(&mut skipped);

    if discovered.is_empty() && report.skipped.is_empty() {
        report.skipped.push(
            "No instances were found in that folder. Point at the other launcher's instances folder (for example .minecraft, ATLauncher/instances, ModrinthApp/profiles, or Prism Launcher/instances)."
                .into(),
        );
        return report;
    }

    let mut used_names: HashSet<String> = existing_names
        .iter()
        .map(|name| name.to_lowercase())
        .collect();
    for item in discovered {
        let name = unique_name(&item.name, &used_names);
        used_names.insert(name.to_lowercase());
        let target = target_dir.join(&name);
        match convert_instance(&item, &target) {
            Ok(warnings) => {
                report.warnings.extend(warnings);
                report.imported.push(Instance {
                    name,
                    version: item.version,
                    loader: item.loader,
                    loader_version: item.loader_version,
                    imported: true,
                });
            }
            Err(error) => report.skipped.push(format!("{}: {error}", item.name)),
        }
    }
    report
}

fn scan(root: &Path, known_versions: &[String]) -> (String, Vec<Discovered>, Vec<String>) {
    if let Some(discovered) = parse_single_instance(root, root, known_versions) {
        let launcher = launcher_label(root);
        return (launcher, vec![discovered], Vec::new());
    }

    let mut discovered = Vec::new();
    let mut skipped = Vec::new();
    let mut counts = [0usize; 6];

    let entries = match std::fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) => return ("Unknown".into(), Vec::new(), vec![error.to_string()]),
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .collect();
    dirs.sort();

    for dir in &dirs {
        let result = if dir.join("instance.json").is_file() {
            counts[0] += 1;
            parse_atlauncher(dir, root, known_versions)
        } else if dir.join("instance.cfg").is_file() || dir.join("mmc-pack.json").is_file() {
            counts[1] += 1;
            parse_prism(dir, root, known_versions)
        } else if dir.join("modrinth.index.json").is_file() || dir.join("profile.json").is_file() {
            counts[2] += 1;
            parse_modrinth(dir, root, known_versions)
        } else if dir.join("minecraftinstance.json").is_file() {
            counts[3] += 1;
            parse_curseforge(dir, root, known_versions)
        } else if dir.join("modpack.json").is_file() {
            counts[4] += 1;
            parse_technic(dir, root, known_versions)
        } else if looks_like_game_dir(dir) {
            counts[5] += 1;
            parse_generic(dir, root, known_versions)
        } else {
            continue;
        };
        match result {
            Ok(Some(instance)) => discovered.push(instance),
            Ok(None) => skipped.push(format!(
                "{}: no usable Minecraft version found.",
                dir.file_name().unwrap_or_default().to_string_lossy()
            )),
            Err(error) => skipped.push(format!(
                "{}: {error}",
                dir.file_name().unwrap_or_default().to_string_lossy()
            )),
        }
    }

    if discovered.is_empty() && root.join("versions").is_dir() {
        match parse_official(root, known_versions) {
            Ok(Some(instance)) => {
                return ("Minecraft Launcher".into(), vec![instance], skipped);
            }
            Ok(None) => {}
            Err(error) => skipped.push(format!("Official launcher: {error}")),
        }
    }

    let names = [
        "ATLauncher",
        "Prism Launcher / MultiMC",
        "Modrinth App",
        "CurseForge",
        "Technic Launcher",
        "Custom instances",
    ];
    let launcher = counts
        .iter()
        .enumerate()
        .max_by_key(|(_, count)| *count)
        .filter(|(_, count)| **count > 0)
        .map(|(index, _)| names[index])
        .unwrap_or("Unknown")
        .to_string();
    (launcher, discovered, skipped)
}

fn launcher_label(dir: &Path) -> String {
    if dir.join("instance.json").is_file() {
        "ATLauncher".into()
    } else if dir.join("instance.cfg").is_file() || dir.join("mmc-pack.json").is_file() {
        "Prism Launcher / MultiMC".into()
    } else if dir.join("modrinth.index.json").is_file() || dir.join("profile.json").is_file() {
        "Modrinth App".into()
    } else if dir.join("minecraftinstance.json").is_file() {
        "CurseForge".into()
    } else if dir.join("modpack.json").is_file() {
        "Technic Launcher".into()
    } else {
        "Custom instances".into()
    }
}

fn parse_single_instance(dir: &Path, root: &Path, known_versions: &[String]) -> Option<Discovered> {
    let result = if dir.join("instance.json").is_file() {
        parse_atlauncher(dir, root, known_versions)
    } else if dir.join("instance.cfg").is_file() || dir.join("mmc-pack.json").is_file() {
        parse_prism(dir, root, known_versions)
    } else if dir.join("modrinth.index.json").is_file() || dir.join("profile.json").is_file() {
        parse_modrinth(dir, root, known_versions)
    } else if dir.join("minecraftinstance.json").is_file() {
        parse_curseforge(dir, root, known_versions)
    } else if dir.join("modpack.json").is_file() {
        parse_technic(dir, root, known_versions)
    } else {
        return None;
    };
    result.ok().flatten()
}

fn read_json(path: &Path) -> Result<Value, String> {
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    serde_json::from_slice(&bytes).map_err(|error| format!("invalid JSON: {error}"))
}

pub(crate) fn is_likely_version(text: &str) -> bool {
    let text = text.trim();
    if text.is_empty() || text.len() > 64 {
        return false;
    }
    let first = text.chars().next().unwrap_or_default();
    first.is_ascii_digit()
        && text.contains('.')
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-' || c == '+')
}

pub(crate) fn normalize_version(raw: &str, known_versions: &[String]) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    if known_versions.iter().any(|v| v.eq_ignore_ascii_case(raw)) {
        return Some(
            known_versions
                .iter()
                .find(|v| v.eq_ignore_ascii_case(raw))
                .cloned()
                .unwrap_or_else(|| raw.to_string()),
        );
    }

    let mut end = 0;
    let mut dots = 0;
    for (index, ch) in raw.char_indices() {
        if ch.is_ascii_digit() {
            end = index + 1;
        } else if ch == '.' && dots < 2 {
            dots += 1;
            end = index + 1;
        } else if end > 0 {
            break;
        }
    }
    let candidate = raw[..end].trim_end_matches('.');
    if is_likely_version(candidate) {
        if let Some(known) = known_versions
            .iter()
            .find(|v| v.eq_ignore_ascii_case(candidate))
        {
            return Some(known.clone());
        }
        return Some(candidate.to_string());
    }
    is_likely_version(raw).then(|| raw.to_string())
}

pub(crate) fn normalize_loader(raw: &str) -> (String, String) {
    let lower = raw.to_lowercase();
    if lower.contains("neoforge") {
        ("NeoForge".into(), clean_loader_version(raw, "neoforge"))
    } else if lower.contains("forge") {
        ("Forge".into(), clean_loader_version(raw, "forge"))
    } else if lower.contains("fabric") {
        ("Fabric".into(), clean_loader_version(raw, "fabric"))
    } else if lower.contains("quilt") {
        ("Quilt".into(), clean_loader_version(raw, "quilt"))
    } else {
        ("Vanilla".into(), "latest".into())
    }
}

fn clean_loader_version(raw: &str, loader_keyword: &str) -> String {
    let lower = raw.to_lowercase();
    let after = lower
        .rfind(loader_keyword)
        .map(|index| {
            raw[index + loader_keyword.len()..]
                .trim_start_matches(|c| c == '-' || c == '_' || c == ' ')
        })
        .unwrap_or("");
    let candidate = after
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '+')
        .next()
        .unwrap_or("");
    if candidate.starts_with(|c: char| c.is_ascii_digit()) && candidate.contains('.') {
        candidate.to_string()
    } else {
        "latest".into()
    }
}

pub(crate) fn sanitize_name(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == ' ' || c == '_' || c == '-' {
                c
            } else {
                ' '
            }
        })
        .collect();
    let mut name = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.chars().count() > 32 {
        name = name.chars().take(32).collect();
        if let Some(last_space) = name.rfind(' ') {
            name.truncate(last_space);
        }
    }
    let name = name.trim().to_string();
    if name.is_empty() {
        "Imported Instance".into()
    } else {
        name
    }
}

pub(crate) fn unique_name(preferred: &str, used: &HashSet<String>) -> String {
    let base = sanitize_name(preferred);
    if !used.contains(&base.to_lowercase()) {
        return base;
    }
    for suffix in 2..100 {
        let marker = format!(" ({suffix})");
        let max_base = 32usize.saturating_sub(marker.len());
        let trimmed: String = base.chars().take(max_base).collect();
        let candidate = format!("{}{}", trimmed.trim_end(), marker);
        if !used.contains(&candidate.to_lowercase()) {
            return candidate;
        }
    }
    sanitize_name(&format!("{base} {}", chrono::Local::now().timestamp()))
}

fn game_dirs(instance_dir: &Path) -> (PathBuf, Option<PathBuf>) {
    let nested = instance_dir.join(".minecraft");
    if nested.is_dir() {
        (nested, Some(instance_dir.to_path_buf()))
    } else {
        (instance_dir.to_path_buf(), None)
    }
}

fn find_icon(
    instance_dir: &Path,
    icons_root: Option<&Path>,
    icon_key: Option<&str>,
) -> Option<PathBuf> {
    let mut candidates = vec![
        instance_dir.join("instance.png"),
        instance_dir.join(".minecraft").join("instance.png"),
        instance_dir.join("icon.png"),
    ];
    if let Some(key) = icon_key {
        let file = if key.ends_with(".png") {
            key.to_string()
        } else {
            format!("{key}.png")
        };
        candidates.push(instance_dir.join(&file));
        if let Some(root) = icons_root {
            candidates.push(root.join("icons").join(&file));
        }
    }
    candidates.into_iter().find(|path| path.is_file())
}

fn parse_atlauncher(
    dir: &Path,
    _root: &Path,
    known_versions: &[String],
) -> Result<Option<Discovered>, String> {
    let json = read_json(&dir.join("instance.json"))?;
    let launcher = json.get("launcher").unwrap_or(&Value::Null);
    let name = launcher
        .get("name")
        .and_then(Value::as_str)
        .map(sanitize_name)
        .unwrap_or_else(|| sanitize_name(&dir_name(dir)));

    let version = json
        .get("id")
        .and_then(Value::as_str)
        .and_then(|v| normalize_version(v, known_versions))
        .or_else(|| {
            launcher
                .get("version")
                .and_then(Value::as_str)
                .and_then(|v| normalize_version(v, known_versions))
        });
    let Some(version) = version else {
        return Ok(None);
    };
    let loader_info = launcher.get("loaderVersion").unwrap_or(&Value::Null);
    let loader_raw = loader_info
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("");
    let loader_version = loader_info
        .get("version")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .unwrap_or("latest")
        .to_string();
    let (loader, _) = normalize_loader(loader_raw);
    let loader_version = if loader == "Vanilla" {
        "latest".into()
    } else {
        loader_version
    };

    let (game_dir, extra_dir) = game_dirs(dir);
    Ok(Some(Discovered {
        name,
        version,
        loader,
        loader_version,
        game_dir,
        extra_dir,
        icon: find_icon(dir, None, None),
    }))
}

fn parse_prism(
    dir: &Path,
    root: &Path,
    known_versions: &[String],
) -> Result<Option<Discovered>, String> {
    let cfg = std::fs::read_to_string(dir.join("instance.cfg")).unwrap_or_default();
    let cfg_values: std::collections::HashMap<&str, &str> = cfg
        .lines()
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.trim(), value.trim().trim_matches('"')))
        .collect();

    let mut version = None;
    let mut loader = "Vanilla".to_string();
    let mut loader_version = "latest".to_string();
    let icon_key = cfg_values.get("iconKey").copied();

    if dir.join("mmc-pack.json").is_file() {
        let pack = read_json(&dir.join("mmc-pack.json"))?;
        if let Some(components) = pack.get("components").and_then(Value::as_array) {
            for component in components {
                let uid = component.get("uid").and_then(Value::as_str).unwrap_or("");
                let ver = component
                    .get("version")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                match uid {
                    "net.minecraft" | "com.mojang" => {
                        if version.is_none() {
                            version = normalize_version(ver, known_versions);
                        }
                    }
                    "net.fabricmc.fabric-loader" => {
                        loader = "Fabric".into();
                        loader_version = ver.to_string();
                    }
                    "net.minecraftforge" => {
                        loader = "Forge".into();
                        loader_version = ver.to_string();
                    }
                    "org.neoforged" => {
                        loader = "NeoForge".into();
                        loader_version = ver.to_string();
                    }
                    "org.quiltmc.quilt-loader" => {
                        loader = "Quilt".into();
                        loader_version = ver.to_string();
                    }
                    _ => {}
                }
            }
        }
    }
    if version.is_none() {
        version = cfg_values
            .get("IntendedVersion")
            .copied()
            .and_then(|v| normalize_version(v, known_versions));
    }
    if loader == "Vanilla" {
        if let Some(kind) = cfg_values.get("loaderType") {
            let (detected, _) = normalize_loader(kind);
            if detected != "Vanilla" {
                loader = detected;
                loader_version = cfg_values
                    .get("LoaderVersion")
                    .copied()
                    .filter(|v| !v.is_empty())
                    .unwrap_or("latest")
                    .to_string();
            }
        }
    }
    let Some(version) = version else {
        return Ok(None);
    };
    let name = cfg_values
        .get("name")
        .copied()
        .map(sanitize_name)
        .unwrap_or_else(|| sanitize_name(&dir_name(dir)));
    let (game_dir, extra_dir) = game_dirs(dir);
    Ok(Some(Discovered {
        name,
        version,
        loader,
        loader_version,
        game_dir,
        extra_dir,
        icon: find_icon(dir, root.parent(), icon_key),
    }))
}

fn parse_modrinth(
    dir: &Path,
    _root: &Path,
    known_versions: &[String],
) -> Result<Option<Discovered>, String> {
    if dir.join("profile.json").is_file() {
        return parse_modrinth_profile(dir, known_versions);
    }
    let json = read_json(&dir.join("modrinth.index.json"))?;
    let version = json
        .get("gameVersion")
        .and_then(Value::as_str)
        .and_then(|v| normalize_version(v, known_versions));
    let Some(version) = version else {
        return Ok(None);
    };
    let mut loader = "Vanilla".to_string();
    let mut loader_version = "latest".to_string();
    if let Some(deps) = json.get("dependencies").and_then(Value::as_object) {
        for (key, value) in deps {
            let Some(ver) = value.as_str() else { continue };
            match key.as_str() {
                "net.fabricmc.fabric-loader" => {
                    loader = "Fabric".into();
                    loader_version = ver.to_string();
                }
                "net.minecraftforge" => {
                    loader = "Forge".into();
                    loader_version = ver.to_string();
                }
                "org.neoforged" => {
                    loader = "NeoForge".into();
                    loader_version = ver.to_string();
                }
                "org.quiltmc.quilt-loader" => {
                    loader = "Quilt".into();
                    loader_version = ver.to_string();
                }
                _ => {}
            }
        }
    }
    let name = json
        .get("name")
        .and_then(Value::as_str)
        .map(sanitize_name)
        .unwrap_or_else(|| sanitize_name(&dir_name(dir)));
    let (game_dir, extra_dir) = game_dirs(dir);
    Ok(Some(Discovered {
        name,
        version,
        loader,
        loader_version,
        game_dir,
        extra_dir,
        icon: find_icon(dir, None, None),
    }))
}

fn parse_modrinth_profile(
    dir: &Path,
    known_versions: &[String],
) -> Result<Option<Discovered>, String> {
    let json = read_json(&dir.join("profile.json"))?;
    let version = json
        .get("game_version")
        .or_else(|| json.get("gameVersion"))
        .and_then(Value::as_str)
        .and_then(|value| normalize_version(value, known_versions));
    let Some(version) = version else {
        return Ok(None);
    };

    let loader_raw = json
        .get("loader")
        .and_then(|value| {
            value
                .as_str()
                .or_else(|| value.get("type").and_then(Value::as_str))
        })
        .unwrap_or("");
    let loader_version_raw = json
        .get("loader_version")
        .or_else(|| json.get("loaderVersion"))
        .or_else(|| json.get("loader").and_then(|loader| loader.get("version")))
        .and_then(Value::as_str)
        .unwrap_or("latest");
    let (loader, parsed_loader_version) = if loader_raw.is_empty() {
        ("Vanilla".to_string(), "latest".to_string())
    } else {
        normalize_loader(&format!("{loader_raw} {loader_version_raw}"))
    };
    let loader_version = if loader == "Vanilla" {
        "latest".into()
    } else if parsed_loader_version == "latest" {
        loader_version_raw.to_string()
    } else {
        parsed_loader_version
    };

    let name = json
        .pointer("/metadata/name")
        .or_else(|| json.get("name"))
        .and_then(Value::as_str)
        .map(sanitize_name)
        .unwrap_or_else(|| sanitize_name(&dir_name(dir)));
    let (game_dir, extra_dir) = game_dirs(dir);
    Ok(Some(Discovered {
        name,
        version,
        loader,
        loader_version,
        game_dir,
        extra_dir,
        icon: find_icon(dir, None, None),
    }))
}

fn parse_curseforge(
    dir: &Path,
    _root: &Path,
    known_versions: &[String],
) -> Result<Option<Discovered>, String> {
    let json = read_json(&dir.join("minecraftinstance.json"))?;
    let loader_info = json.get("baseModLoader").unwrap_or(&Value::Null);
    let version = json
        .get("gameVersion")
        .and_then(Value::as_str)
        .or_else(|| loader_info.get("minecraftVersion").and_then(Value::as_str))
        .and_then(|v| normalize_version(v, known_versions));
    let Some(version) = version else {
        return Ok(None);
    };
    let loader_name = loader_info
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("");
    let loader_ver = loader_info
        .get("forgeVersion")
        .or_else(|| loader_info.get("fabricVersion"))
        .or_else(|| loader_info.get("neoforgeVersion"))
        .or_else(|| loader_info.get("quiltVersion"))
        .and_then(Value::as_str)
        .unwrap_or("latest");
    let (loader, loader_version) = if loader_name.is_empty() {
        ("Vanilla".into(), "latest".into())
    } else {
        normalize_loader(&format!("{loader_name} {loader_ver}"))
    };
    let name = json
        .get("name")
        .and_then(Value::as_str)
        .map(sanitize_name)
        .unwrap_or_else(|| sanitize_name(&dir_name(dir)));
    let (game_dir, extra_dir) = game_dirs(dir);
    Ok(Some(Discovered {
        name,
        version,
        loader,
        loader_version,
        game_dir,
        extra_dir,
        icon: find_icon(dir, None, None),
    }))
}

fn parse_technic(
    dir: &Path,
    _root: &Path,
    known_versions: &[String],
) -> Result<Option<Discovered>, String> {
    let json = read_json(&dir.join("modpack.json"))?;
    let version = json
        .get("gameVersion")
        .or_else(|| json.get("minecraftVersion"))
        .and_then(Value::as_str)
        .and_then(|v| normalize_version(v, known_versions));
    let Some(version) = version else {
        return Ok(None);
    };
    let loader_raw = json
        .get("loader")
        .and_then(Value::as_str)
        .or_else(|| json.get("modLoader").and_then(Value::as_str))
        .unwrap_or("");
    let (loader, loader_version) = if loader_raw.is_empty() {
        ("Vanilla".into(), "latest".into())
    } else {
        normalize_loader(loader_raw)
    };
    let name = json
        .get("name")
        .and_then(Value::as_str)
        .map(sanitize_name)
        .unwrap_or_else(|| sanitize_name(&dir_name(dir)));
    let (game_dir, extra_dir) = game_dirs(dir);
    Ok(Some(Discovered {
        name,
        version,
        loader,
        loader_version,
        game_dir,
        extra_dir,
        icon: find_icon(dir, None, None),
    }))
}

fn parse_official(root: &Path, known_versions: &[String]) -> Result<Option<Discovered>, String> {
    let mut best: Option<(String, String, String)> = None;
    if let Ok(entries) = std::fs::read_dir(root.join("versions")) {
        for entry in entries.flatten() {
            let json_path = entry
                .path()
                .join(format!("{}.json", entry.file_name().to_string_lossy()));
            if !json_path.is_file() {
                continue;
            }
            let Ok(json) = read_json(&json_path) else {
                continue;
            };
            let Some(id) = json.get("id").and_then(Value::as_str) else {
                continue;
            };
            let Some(version) = normalize_version(id, known_versions) else {
                continue;
            };
            if json.get("inheritsFrom").and_then(Value::as_str).is_some() {
                let (loader, loader_ver) = normalize_loader(id);
                if loader != "Vanilla"
                    && best
                        .as_ref()
                        .is_some_and(|(v, l, _)| *v == version && *l == "Vanilla")
                {
                    best = Some((version.clone(), loader, loader_ver));
                }
                continue;
            }
            let is_release = json.get("type").and_then(Value::as_str) == Some("release");
            let score = |v: &str, release: bool| -> (bool, bool, u32, u32, u32) {
                let nums: Vec<u32> = v
                    .split(|c: char| !c.is_ascii_digit())
                    .filter(|part| !part.is_empty())
                    .filter_map(|part| part.parse().ok())
                    .collect();
                (
                    known_versions.iter().any(|known| known == v),
                    release,
                    nums.first().copied().unwrap_or(0),
                    nums.get(1).copied().unwrap_or(0),
                    nums.get(2).copied().unwrap_or(0),
                )
            };
            let preferred = best
                .as_ref()
                .is_none_or(|(current, _, _)| score(&version, is_release) > score(current, false));
            if preferred {
                best = Some((version, "Vanilla".into(), "latest".into()));
            }
        }
    }
    let Some((version, loader, loader_version)) = best else {
        return Ok(None);
    };
    let name = sanitize_name(&dir_name(root));
    Ok(Some(Discovered {
        name,
        version,
        loader,
        loader_version,
        game_dir: root.to_path_buf(),
        extra_dir: None,
        icon: find_icon(root, None, None),
    }))
}

fn looks_like_game_dir(dir: &Path) -> bool {
    [
        "saves",
        "mods",
        "config",
        "options.txt",
        "resourcepacks",
        "shaderpacks",
        "servers.dat",
    ]
    .iter()
    .any(|entry| dir.join(entry).exists())
}

fn parse_generic(
    dir: &Path,
    _root: &Path,
    known_versions: &[String],
) -> Result<Option<Discovered>, String> {
    let folder = dir_name(dir);
    let version = normalize_version(&folder, known_versions);
    let Some(version) = version else {
        return Ok(None);
    };
    let (loader, loader_version) = normalize_loader(&folder);
    let loader_version = if loader == "Vanilla" {
        "latest".into()
    } else {
        loader_version
    };
    let (game_dir, extra_dir) = game_dirs(dir);
    Ok(Some(Discovered {
        name: sanitize_name(&folder),
        version,
        loader,
        loader_version,
        game_dir,
        extra_dir,
        icon: find_icon(dir, None, None),
    }))
}

fn dir_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_else(|| path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

fn convert_instance(item: &Discovered, target: &Path) -> Result<Vec<String>, String> {
    std::fs::create_dir_all(target).map_err(|error| error.to_string())?;
    let mut warnings = Vec::new();

    if let Some(extra) = &item.extra_dir {
        copy_game_contents(extra, target, &mut warnings);
    }
    copy_game_contents(&item.game_dir, target, &mut warnings);

    if let Some(icon) = &item.icon {
        if let Err(error) = crate::convert_instance_icon(icon, &target.join("instance.png")) {
            warnings.push(format!("Could not import the instance icon: {error}"));
        }
    }
    Ok(warnings)
}

fn copy_game_contents(source: &Path, target: &Path, warnings: &mut Vec<String>) {
    let entries = match std::fs::read_dir(source) {
        Ok(entries) => entries,
        Err(error) => {
            warnings.push(format!("Could not read {}: {error}", source.display()));
            return;
        }
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || SKIP_ENTRIES.contains(&name.as_str()) {
            continue;
        }
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_symlink() {
            continue;
        }
        let destination = target.join(&name);
        let result = if kind.is_dir() {
            copy_tree(&entry.path(), &destination)
        } else {
            std::fs::copy(entry.path(), &destination).map(|_| ())
        };
        if let Err(error) = result {
            warnings.push(format!(
                "Could not copy {}: {error}",
                entry.path().display()
            ));
        }
    }
}

fn copy_tree(source: &Path, destination: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(destination)?;
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            continue;
        }
        let target = destination.join(entry.file_name());
        if kind.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, contents: &str) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, contents).unwrap();
    }

    #[test]
    fn sanitizes_and_deduplicates_names() {
        assert_eq!(sanitize_name("Katto's Shenanigans!"), "Katto s Shenanigans");
        assert_eq!(sanitize_name("   "), "Imported Instance");
        let mut used = HashSet::from(["my instance".to_string()]);
        assert_eq!(unique_name("My Instance", &used), "My Instance (2)");
        used.insert("my instance (2)".to_string());
        assert_eq!(unique_name("My Instance", &used), "My Instance (3)");
    }

    #[test]
    fn normalizes_versions_and_loaders() {
        let known = vec!["1.20.1".into(), "1.21.1".into(), "26.4.1".into()];
        assert_eq!(
            normalize_version("1.20.1-forge-47.2.0", &known).as_deref(),
            Some("1.20.1")
        );
        assert_eq!(normalize_version("Oooo chicken mayo", &known), None);
        assert_eq!(
            normalize_loader("neoforge 21.1.0"),
            ("NeoForge".into(), "21.1.0".into())
        );
        assert_eq!(
            normalize_loader("Fabric"),
            ("Fabric".into(), "latest".into())
        );
    }

    #[test]
    fn imports_atlauncher_layout() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("instances");
        let src = root.join("ChangedBuilding");
        write(
            &src.join("instance.json"),
            r#"{"id":"1.20.1","launcher":{"name":"Changed Building","version":"1.0.0","loaderVersion":{"type":"Forge","version":"47.4.10"}}}"#,
        );
        write(&src.join("mods/example.jar"), "jar");
        write(&src.join("saves/Test/level.dat"), "world");
        write(&src.join("options.txt"), "gamma:1.0");
        write(&src.join("logs/latest.log"), "secret launcher log");

        let target = dir.path().join("catstrolith-instances");
        let report = import_from_folder(&root, &[], &["1.20.1".into()], &target);
        assert_eq!(report.launcher, "ATLauncher");
        assert_eq!(report.imported.len(), 1);
        let imported = &report.imported[0];
        assert_eq!(imported.name, "Changed Building");
        assert_eq!(imported.version, "1.20.1");
        assert_eq!(imported.loader, "Forge");
        assert_eq!(imported.loader_version, "47.4.10");
        assert!(target.join("Changed Building/mods/example.jar").is_file());
        assert!(
            target
                .join("Changed Building/saves/Test/level.dat")
                .is_file()
        );
        assert!(target.join("Changed Building/options.txt").is_file());
        assert!(!target.join("Changed Building/instance.json").exists());
        assert!(!target.join("Changed Building/logs").exists());
    }

    #[test]
    fn imports_prism_layout_with_nested_minecraft() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Prism/instances");
        let src = root.join("Fabric Pack");
        write(
            &src.join("instance.cfg"),
            "name=Fabric Pack\niconKey=pack\n",
        );
        write(
            &src.join("mmc-pack.json"),
            r#"{"components":[{"uid":"net.minecraft","version":"1.21.1"},{"uid":"net.fabricmc.fabric-loader","version":"0.16.10"}]}"#,
        );
        write(&src.join(".minecraft/mods/fabric-api.jar"), "jar");
        write(
            &src.join("instance.cfg"),
            "name=Fabric Pack\niconKey=pack\n",
        );

        let target = dir.path().join("target");
        let report = import_from_folder(&root, &[], &["1.21.1".into()], &target);
        assert_eq!(report.launcher, "Prism Launcher / MultiMC");
        assert_eq!(report.imported.len(), 1);
        assert_eq!(report.imported[0].version, "1.21.1");
        assert_eq!(report.imported[0].loader, "Fabric");
        assert_eq!(report.imported[0].loader_version, "0.16.10");
        assert!(target.join("Fabric Pack/mods/fabric-api.jar").is_file());
        assert!(!target.join("Fabric Pack/instance.cfg").exists());
    }

    #[test]
    fn imports_modrinth_and_curseforge_profiles() {
        let dir = tempfile::tempdir().unwrap();
        let modrinth = dir.path().join("ModrinthApp/profiles");
        write(
            &modrinth.join("My Pack/modrinth.index.json"),
            r#"{"name":"My Pack","gameVersion":"1.20.1","dependencies":{"net.fabricmc.fabric-loader":"0.15.0"}}"#,
        );
        write(&modrinth.join("My Pack/mods/a.jar"), "jar");
        let report =
            import_from_folder(&modrinth, &[], &["1.20.1".into()], &dir.path().join("out1"));
        assert_eq!(report.launcher, "Modrinth App");
        assert_eq!(report.imported[0].loader, "Fabric");
        assert_eq!(report.imported[0].loader_version, "0.15.0");

        let curse = dir.path().join("CurseForge/instances");
        write(
            &curse.join("Forge Pack/minecraftinstance.json"),
            r#"{"name":"Forge Pack","gameVersion":"1.20.1","baseModLoader":{"name":"Forge","forgeVersion":"47.2.0"}}"#,
        );
        let report = import_from_folder(&curse, &[], &["1.20.1".into()], &dir.path().join("out2"));
        assert_eq!(report.launcher, "CurseForge");
        assert_eq!(report.imported[0].loader, "Forge");
        assert_eq!(report.imported[0].loader_version, "47.2.0");
    }

    #[test]
    fn imports_official_and_generic_folders() {
        let dir = tempfile::tempdir().unwrap();
        let dot_mc = dir.path().join(".minecraft");
        write(
            &dot_mc.join("versions/1.20.1/1.20.1.json"),
            r#"{"id":"1.20.1","type":"release"}"#,
        );
        write(&dot_mc.join("saves/World/level.dat"), "world");
        let report = import_from_folder(&dot_mc, &[], &["1.20.1".into()], &dir.path().join("out1"));
        assert_eq!(report.launcher, "Minecraft Launcher");
        assert_eq!(report.imported[0].version, "1.20.1");
        assert!(
            dir.path()
                .join("out1/minecraft/saves/World/level.dat")
                .is_file()
        );

        let generic = dir.path().join("custom");
        write(&generic.join("1.20.1-Forge/mods/b.jar"), "jar");
        let report =
            import_from_folder(&generic, &[], &["1.20.1".into()], &dir.path().join("out2"));
        assert_eq!(report.launcher, "Custom instances");
        assert_eq!(report.imported[0].loader, "Forge");
    }
}
