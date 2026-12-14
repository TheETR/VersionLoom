// VersionLoom by TheETR (https://github.com/TheETR/VersionLoom). MIT License, see LICENSE.

//! Which targets can be built for which Minecraft version, from what Mojang, Paper and Fabric publish.
//!
//! Everything here is pure: the network side lives in sources.rs and is handed in as a Catalog, so the
//! rules can be tested with made-up data.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::{Target, Values};
use crate::{time, versions, Result};

pub trait Catalog {
    fn paper_available(&mut self, minecraft: &str) -> Result<bool>;
    fn fabric_api(&mut self, minecraft: &str) -> Result<Option<String>>;
    fn fabric_game(&mut self, minecraft: &str) -> Result<bool>;
    fn fabric_loader(&mut self) -> Result<String>;
    /// Newest NeoForge for this Minecraft version: (version, is_beta). Stable ones win over betas.
    fn neoforge(&mut self, minecraft: &str) -> Result<Option<(String, bool)>>;
    /// Forge's recommended (or else latest) build for this Minecraft version.
    fn forge(&mut self, minecraft: &str) -> Result<Option<String>>;
    fn quilt_game(&mut self, minecraft: &str) -> Result<bool>;
    fn quilt_loader(&mut self) -> Result<String>;
    /// Does Folia (PaperMC's regionised fork) have a build for this Minecraft version?
    fn folia_available(&mut self, _minecraft: &str) -> Result<bool> {
        Ok(false)
    }
    /// Newest Yarn mappings build for this Minecraft version (1.21.4+build.8).
    fn yarn(&mut self, _minecraft: &str) -> Result<Option<String>> {
        Ok(None)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Availability {
    /// available | pending | unavailable
    pub status: String,
    #[serde(default)]
    pub values: Values,
    #[serde(default)]
    pub reason: String,
}

impl Availability {
    pub fn new(status: &str, reason: &str) -> Self {
        Availability { status: status.into(), values: Values::new(), reason: reason.into() }
    }

    pub fn available(values: Values) -> Self {
        Availability { status: "available".into(), values, reason: String::new() }
    }

    pub fn is_available(&self) -> bool {
        self.status == "available"
    }
}

/// Can this target be built for this Minecraft version right now?
///
/// "pending" means: not yet, but the Minecraft version is new and the missing piece (a Paper build,
/// Fabric API) usually follows within the target's wait_days. VersionLoom may hold a new hotfix back
/// for that long so it can join its sibling's release instead of being published without the jar.
pub fn availability(target: &Target, minecraft: &str, days: Option<i64>, catalog: &mut dyn Catalog) -> Result<Availability> {
    if !target.supports(minecraft) {
        let reason = if target.minimum.is_empty() { "out of range".to_string() } else { format!("{} starts at {}", target.id, target.minimum) };
        return Ok(Availability::new("unavailable", &reason));
    }
    let fresh = days.is_some_and(|d| d <= target.wait_days);
    let later = |reason: &str| Availability::new(if fresh { "pending" } else { "unavailable" }, reason);
    let mut values = Values::new();
    match target.platform.as_str() {
        "paper" => {
            if !catalog.paper_available(minecraft)? {
                return Ok(later("Paper has no build for it yet"));
            }
        }
        "folia" => {
            if !catalog.folia_available(minecraft)? {
                return Ok(later("Folia has no build for it"));
            }
        }
        "fabric" => {
            if !catalog.fabric_game(minecraft)? {
                return Ok(later("Fabric does not support it yet"));
            }
            values.insert("fabric_loader".into(), catalog.fabric_loader()?);
            if regex::Regex::new(r"\{\{\s*yarn\s*\}\}").unwrap().is_match(&target.command) {
                match catalog.yarn(minecraft)? {
                    Some(y) => {
                        values.insert("yarn".into(), y);
                    }
                    None => return Ok(later("Yarn mappings are not out for it yet")),
                }
            }
            if target.fabric_api {
                match catalog.fabric_api(minecraft)? {
                    Some(api) => {
                        values.insert("fabric_api".into(), api);
                    }
                    None => return Ok(later("Fabric API is not out for it yet")),
                }
            }
        }
        "quilt" => {
            if !catalog.quilt_game(minecraft)? {
                return Ok(later("Quilt does not support it yet"));
            }
            values.insert("quilt_loader".into(), catalog.quilt_loader()?);
            if target.fabric_api {
                match catalog.fabric_api(minecraft)? {
                    Some(api) => {
                        values.insert("fabric_api".into(), api);
                    }
                    None => return Ok(later("Fabric API is not out for it yet")),
                }
            }
        }
        "neoforge" => match catalog.neoforge(minecraft)? {
            Some((v, beta)) if !beta || target.neoforge_beta => {
                values.insert("neoforge".into(), v);
            }
            Some(_) => return Ok(later("only a beta of NeoForge is out for it (set neoforge_beta = true to build against it)")),
            None => return Ok(later("NeoForge does not support it yet")),
        },
        "forge" => match catalog.forge(minecraft)? {
            Some(v) => {
                values.insert("forge".into(), v);
            }
            None => return Ok(later("Forge does not support it yet")),
        },
        _ => {}
    }
    Ok(Availability::available(values))
}

// ----------------------------------------------------------------------------- Fabric API lookups

/// Fabric API versions look like 0.97.6+1.20.5; only the part before '+' is compared.
pub fn semver_core(version: &str) -> Vec<u64> {
    let core = version.split('+').next().unwrap_or("");
    core.split(['.', '-']).map(|p| p.parse().unwrap_or(0)).collect()
}

/// The highest version, the first of equals winning.
fn newest<'a, I: IntoIterator<Item = &'a String>>(items: I) -> Option<String> {
    let mut best: Option<&String> = None;
    for item in items {
        if best.is_none_or(|b| semver_core(item) > semver_core(b)) {
            best = Some(item);
        }
    }
    best.cloned()
}

/// Fabric API to build against.
///
/// Newer Fabric API versions end in +<minecraft version>. Older ones often name only the family
/// (0.28.5+1.14 is for 1.14.4), so for those Modrinth's listing, which names the exact Minecraft
/// versions of every Fabric API file, decides. Only versions that exist on Fabric's Maven are used.
pub fn fabric_api_for(minecraft: &str, maven: &[String], modrinth: &std::collections::BTreeMap<String, Vec<String>>) -> Option<String> {
    let suffix = format!("+{minecraft}");
    if let Some(exact) = newest(maven.iter().filter(|v| v.ends_with(&suffix))) {
        return Some(exact);
    }
    newest(modrinth.get(minecraft).into_iter().flatten().filter(|v| maven.contains(v)))
}

/// Modrinth's version list for Fabric API as {minecraft version: [fabric api versions]}.
pub fn modrinth_index(entries: &Value) -> std::collections::BTreeMap<String, Vec<String>> {
    let mut index: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    for entry in entries.as_array().into_iter().flatten() {
        let fabric = entry["loaders"].as_array().is_some_and(|l| l.iter().any(|x| x == "fabric"));
        let Some(number) = entry["version_number"].as_str() else { continue };
        if !fabric {
            continue;
        }
        for mc in entry["game_versions"].as_array().into_iter().flatten().filter_map(|v| v.as_str()) {
            index.entry(mc.to_string()).or_default().push(number.to_string());
        }
    }
    index
}

pub fn stable_loader(entries: &Value) -> Option<String> {
    let list = entries.as_array()?;
    list.iter()
        .find(|e| e["stable"].as_bool() == Some(true))
        .or_else(|| list.first())
        .and_then(|e| e["version"].as_str())
        .map(|s| s.to_string())
}

/// Paper's /v3/projects/paper answer lists versions grouped by family.
pub fn paper_version_list(project: &Value) -> std::collections::BTreeSet<String> {
    let strings = |v: &Value| -> Vec<String> {
        v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect()
    };
    match &project["versions"] {
        Value::Object(groups) => groups.values().flat_map(strings).collect(),
        other => strings(other).into_iter().collect(),
    }
}

// ----------------------------------------------------------------------------- NeoForge, Forge, Quilt

/// The Minecraft version a NeoForge version is for. NeoForge numbers its builds after Minecraft:
/// 20.4.237 is for 1.20.4, 21.0.x for 1.21, and from Minecraft 26.1 on the full version comes first
/// (26.1.0.x is for 26.1, 26.1.1.x for 26.1.1).
pub fn neoforge_minecraft(version: &str) -> Option<String> {
    let core = version.split(['-', '+']).next()?;
    let parts: Vec<u64> = core.split('.').map(|p| p.parse().ok()).collect::<Option<Vec<u64>>>()?;
    let mc = match parts.as_slice() {
        [major, minor, patch, _build] if *major >= 25 => {
            if *patch == 0 { format!("{major}.{minor}") } else { format!("{major}.{minor}.{patch}") }
        }
        [major, minor, _build] if *major >= 20 && *major < 25 => {
            if *minor == 0 { format!("1.{major}") } else { format!("1.{major}.{minor}") }
        }
        _ => return None,
    };
    versions::is_release(&mc).then_some(mc)
}

pub fn is_beta(version: &str) -> bool {
    let v = version.to_ascii_lowercase();
    ["-beta", "-alpha", "-pre", "-rc", "-snapshot"].iter().any(|s| v.contains(s))
}

/// NeoForge's Maven versions as {minecraft version: (newest version, is it a beta)}, preferring stable ones.
pub fn neoforge_index(all: &[String]) -> std::collections::BTreeMap<String, (String, bool)> {
    let mut by_mc: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    for v in all {
        if let Some(mc) = neoforge_minecraft(v) {
            by_mc.entry(mc).or_default().push(v.clone());
        }
    }
    by_mc
        .into_iter()
        .filter_map(|(mc, list)| {
            let stable = newest(list.iter().filter(|v| !is_beta(v)));
            let pick = match stable {
                Some(s) => (s, false),
                None => (newest(list.iter())?, true),
            };
            Some((mc, pick))
        })
        .collect()
}

/// Forge's promotions_slim.json as {minecraft version: build}, recommended builds first.
pub fn forge_index(promotions: &Value) -> std::collections::BTreeMap<String, String> {
    let mut out: std::collections::BTreeMap<String, String> = Default::default();
    let Some(promos) = promotions["promos"].as_object() else { return out };
    for kind in ["latest", "recommended"] {
        for (key, build) in promos {
            let Some(mc) = key.strip_suffix(&format!("-{kind}")) else { continue };
            if let (true, Some(b)) = (versions::is_release(mc), build.as_str()) {
                out.insert(mc.to_string(), b.to_string());
            }
        }
    }
    out
}

/// Maven metadata lists versions as <version>…</version>.
pub fn maven_versions(xml: &str) -> Vec<String> {
    xml.split("<version>").skip(1).filter_map(|part| part.split_once("</version>").map(|(v, _)| v.trim().to_string())).collect()
}

/// Fabric meta lists Yarn builds for a Minecraft version newest first; take the highest build number.
pub fn yarn_pick(entries: &Value) -> Option<String> {
    entries
        .as_array()?
        .iter()
        .filter_map(|e| Some((e["build"].as_u64().unwrap_or(0), e["version"].as_str()?.to_string())))
        .max_by_key(|(b, _)| *b)
        .map(|(_, v)| v)
}

/// Quilt Loader: the newest version that is not a beta.
pub fn quilt_loader_pick(entries: &Value) -> Option<String> {
    let list = entries.as_array()?;
    list.iter()
        .filter_map(|e| e["version"].as_str())
        .find(|v| !v.contains('-'))
        .or_else(|| list.first().and_then(|e| e["version"].as_str()))
        .map(String::from)
}

/// A Minecraft release from Mojang's manifest.
#[derive(Debug, Clone)]
pub struct Release {
    pub version: String,
    pub days: i64,
    pub details_url: String,
}

/// Plain release versions from Mojang's manifest, oldest first.
pub fn minecraft_releases(manifest: &Value, now: i64) -> Vec<Release> {
    let mut out: Vec<Release> = manifest["versions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| e["type"] == "release")
        .filter_map(|e| {
            let version = e["id"].as_str()?;
            if !versions::is_release(version) {
                return None;
            }
            let released = time::parse(e["releaseTime"].as_str()?)?;
            Some(Release {
                version: version.to_string(),
                days: time::days_between(released, now),
                details_url: e["url"].as_str().unwrap_or("").to_string(),
            })
        })
        .collect();
    out.sort_by(|a, b| versions::cmp(&a.version, &b.version));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn exact_fabric_api_first() {
        let maven = s(&["0.97.6+1.20.5", "0.97.8+1.20.5", "0.97.10+1.20.5", "0.100.0+1.21"]);
        assert_eq!(fabric_api_for("1.20.5", &maven, &Default::default()).as_deref(), Some("0.97.10+1.20.5"));
        assert_eq!(fabric_api_for("1.20.6", &maven, &Default::default()), None);
    }

    #[test]
    fn old_fabric_api_from_modrinth() {
        let maven = s(&["0.28.5+1.14", "0.28.4+1.14", "0.4.1+build.245-1.14"]);
        let modrinth = modrinth_index(&json!([
            {"version_number": "0.28.5+1.14", "loaders": ["fabric"], "game_versions": ["1.14.4"]},
            {"version_number": "0.28.4+1.14", "loaders": ["fabric"], "game_versions": ["1.14.4", "1.14.3"]},
            {"version_number": "0.99+gone", "loaders": ["fabric"], "game_versions": ["1.14.4"]},
            {"version_number": "0.1+quilt", "loaders": ["quilt"], "game_versions": ["1.14.4"]}
        ]));
        assert_eq!(fabric_api_for("1.14.4", &maven, &modrinth).as_deref(), Some("0.28.5+1.14"));
        assert_eq!(fabric_api_for("1.14.3", &maven, &modrinth).as_deref(), Some("0.28.4+1.14"));
    }

    #[test]
    fn paper_versions_and_loader() {
        let listed = paper_version_list(&json!({"versions": {"1.21": ["1.21.1", "1.21"], "1.20": ["1.20.6"]}}));
        assert_eq!(listed.into_iter().collect::<Vec<_>>(), s(&["1.20.6", "1.21", "1.21.1"]));
        assert_eq!(stable_loader(&json!([{"version": "0.19.0", "stable": false}, {"version": "0.18.6", "stable": true}])).as_deref(), Some("0.18.6"));
    }

    #[test]
    fn neoforge_versions() {
        assert_eq!(neoforge_minecraft("20.4.237").as_deref(), Some("1.20.4"));
        assert_eq!(neoforge_minecraft("21.0.167").as_deref(), Some("1.21"));
        assert_eq!(neoforge_minecraft("21.1.77").as_deref(), Some("1.21.1"));
        assert_eq!(neoforge_minecraft("20.2.3-beta").as_deref(), Some("1.20.2"));
        assert_eq!(neoforge_minecraft("26.1.0.5").as_deref(), Some("26.1"));
        assert_eq!(neoforge_minecraft("26.1.1.2-beta").as_deref(), Some("26.1.1"));
        assert_eq!(neoforge_minecraft("47.1.82"), None);
        assert_eq!(neoforge_minecraft("garbage"), None);
        let index = neoforge_index(&s(&["21.0.98", "21.0.167", "21.0.200-beta", "21.2.0-beta", "21.2.1-beta", "20.4.237"]));
        assert_eq!(index["1.21"], ("21.0.167".to_string(), false));
        assert_eq!(index["1.21.2"], ("21.2.1-beta".to_string(), true));
        assert_eq!(index["1.20.4"], ("20.4.237".to_string(), false));
    }

    #[test]
    fn forge_and_quilt() {
        let index = forge_index(&json!({"promos": {
            "1.20.1-latest": "47.3.22", "1.20.1-recommended": "47.3.0", "1.21.4-latest": "54.0.12", "1.7.10_pre4-latest": "x"
        }}));
        assert_eq!(index["1.20.1"], "47.3.0");
        assert_eq!(index["1.21.4"], "54.0.12");
        assert_eq!(index.len(), 2);
        let xml = "<metadata><versions><version>1.0</version><version> 1.1 </version></versions></metadata>";
        assert_eq!(maven_versions(xml), s(&["1.0", "1.1"]));
        assert_eq!(quilt_loader_pick(&json!([{"version": "0.30.0-beta.1"}, {"version": "0.29.2"}])).as_deref(), Some("0.29.2"));
        assert_eq!(quilt_loader_pick(&json!([{"version": "0.30.0-beta.1"}])).as_deref(), Some("0.30.0-beta.1"));
    }

    #[test]
    fn mojang_manifest() {
        let manifest = json!({"versions": [
            {"id": "1.21.1", "type": "release", "releaseTime": "2024-08-08T12:24:45+00:00", "url": "u2"},
            {"id": "24w33a", "type": "snapshot", "releaseTime": "2024-08-15T12:00:00+00:00", "url": "x"},
            {"id": "1.21", "type": "release", "releaseTime": "2024-06-13T08:24:03+00:00", "url": "u1"}
        ]});
        let now = time::parse("2024-08-10T12:24:45Z").unwrap();
        let r = minecraft_releases(&manifest, now);
        assert_eq!(r.iter().map(|x| x.version.as_str()).collect::<Vec<_>>(), ["1.21", "1.21.1"]);
        assert_eq!(r[1].days, 2);
        assert_eq!(r[0].details_url, "u1");
    }
}
