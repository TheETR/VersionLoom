// VersionLoom by TheETR (https://github.com/TheETR/VersionLoom). MIT License, see LICENSE.

//! Sending released jars on to Modrinth, CurseForge and Hangar.
//!
//! Nothing is built here: the jars are the GitHub release assets, and everything a store asks for
//! (Minecraft versions, loaders, a version number, the changelog) comes from the release info that
//! VersionLoom keeps in each release. What was sent is written back into that info, so the next run
//! only sends what is new.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{json, Value};

use crate::config::{render, Config, Store, Target, Values};
use crate::github::{assets, id, text};
use crate::model::{extract, ReleaseInfo, UploadRecord};
use crate::{fail, notes, versions, Result};

/// What to do with one jar for one store.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Not on the store yet, or the jar changed: send it.
    Upload,
    /// Already there, but it now covers more Minecraft versions; change the listed versions.
    Relist,
    /// Nothing to send.
    Done,
    /// Nothing VersionLoom can do; the reason is shown.
    Skip(String),
}

/// One jar for one store.
#[derive(Debug, Clone)]
pub struct Unit {
    pub store: Store,
    pub target: String,
    /// "store/target", the key of the record in the release info
    pub key: String,
    /// The release whose info keeps the record
    pub home: String,
    pub release_id: u64,
    pub asset: Value,
    pub file: String,
    pub fingerprint: String,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub version_number: String,
    pub name: String,
    pub changelog: String,
    pub previous: Option<UploadRecord>,
    pub action: Action,
}

impl Unit {
    pub fn pending(&self) -> bool {
        matches!(self.action, Action::Upload | Action::Relist)
    }

    pub fn asset_id(&self) -> u64 {
        id(&self.asset)
    }
}

/// The environment variable that holds a store's token.
pub fn token_name(platform: &str) -> &'static str {
    match platform {
        "modrinth" => "MODRINTH_TOKEN",
        "curseforge" => "CURSEFORGE_TOKEN",
        _ => "HANGAR_TOKEN",
    }
}

pub fn token(platform: &str) -> Option<String> {
    std::env::var(token_name(platform)).ok().map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
}

/// The notes a reader sees, without the hidden release info.
pub fn visible_notes(body: &str) -> String {
    match body.find("<!-- versionloom ") {
        Some(i) => body[..i].trim_end().to_string(),
        None => body.trim_end().to_string(),
    }
}

/// Every jar each configured store should have, for the current plugin version (or all of them).
pub fn plan(config: &Config, releases: &[Value], current: &str, all: bool) -> Result<Vec<Unit>> {
    let mut found: Vec<(Value, ReleaseInfo)> = releases
        .iter()
        .filter_map(|r| extract(r["body"].as_str()).map(|i| (r.clone(), i)))
        .filter(|(_, i)| all || i.plugin_version == current)
        .filter(|(_, i)| !i.minecraft_versions.is_empty())
        .collect();
    found.sort_by(|a, b| versions::cmp(&a.1.minecraft_versions[0], &b.1.minecraft_versions[0]));
    let mut units = Vec::new();
    for store in &config.upload.stores {
        let chosen: Vec<&Target> = config.targets.iter().filter(|t| store.wants(t)).collect();
        let several = chosen.len() > 1;
        for target in chosen {
            let built = |info: &ReleaseInfo| {
                let s = info.state(&target.id);
                s.status == "built" && s.asset.as_ref().is_some_and(|a| !a.is_empty())
            };
            if target.per_version() {
                for (release, info) in found.iter().filter(|(_, i)| built(i)) {
                    units.push(unit(config, store, target, several, release, info, info.minecraft_versions.clone(), info.uploads.get(&key(store, target)).cloned(), current)?);
                }
                continue;
            }
            // Built once: one jar per plugin version, listed for every Minecraft version it was released for.
            let mut by_version: BTreeMap<String, Vec<&(Value, ReleaseInfo)>> = BTreeMap::new();
            for entry in found.iter().filter(|(_, i)| built(i)) {
                by_version.entry(entry.1.plugin_version.clone()).or_default().push(entry);
            }
            for group in by_version.values() {
                let (release, info) = *group.last().unwrap();
                let every: BTreeSet<String> = group.iter().flat_map(|(_, i)| i.minecraft_versions.iter().cloned()).collect();
                let previous = info.uploads.get(&key(store, target)).cloned().or_else(|| group.iter().rev().find_map(|(_, i)| i.uploads.get(&key(store, target)).cloned()));
                units.push(unit(config, store, target, several, release, info, versions::sort(every), previous, current)?);
            }
        }
    }
    Ok(units)
}

pub fn key(store: &Store, target: &Target) -> String {
    format!("{}/{}", store.platform, target.id)
}

#[allow(clippy::too_many_arguments)]
fn unit(
    config: &Config,
    store: &Store,
    target: &Target,
    several: bool,
    release: &Value,
    info: &ReleaseInfo,
    game_versions: Vec<String>,
    previous: Option<UploadRecord>,
    current: &str,
) -> Result<Unit> {
    let state = info.state(&target.id);
    let file = state.asset.clone().unwrap_or_default();
    let asset = assets(release).into_iter().find(|a| text(a, "name") == file).unwrap_or(Value::Null);
    let first = game_versions.first().cloned().unwrap_or_default();
    let last = game_versions.last().cloned().unwrap_or_default();
    let mut values: Values = Values::new();
    for (k, v) in [
        ("name", config.name.as_str()),
        ("version", info.plugin_version.as_str()),
        ("version_number", info.version_number.as_str()),
        ("target", target.id.as_str()),
        ("label", target.label.as_str()),
        ("first", first.as_str()),
        ("last", last.as_str()),
    ] {
        values.insert(k.into(), v.into());
    }
    values.insert("minecraft".into(), versions::human_list(&game_versions));
    let template = if !store.version.is_empty() {
        store.version.clone()
    } else {
        let base = if target.per_version() { "{{version_number}}" } else { "{{version}}" };
        if several { format!("{base}-{{{{target}}}}") } else { base.to_string() }
    };
    let version_number = render(&template, &values, &format!("upload.{}.version", store.platform))?;
    let title = if target.per_version() {
        notes::title(config, info, current)?
    } else {
        format!("{} v{}", config.name, info.plugin_version)
    };
    let name = if several || !target.per_version() { format!("{title} ({})", target.label) } else { title };
    let loaders = if state.loaders.is_empty() { target.loaders.clone() } else { state.loaders.clone() };

    let asset_id = id(&asset);
    let fingerprint = state.fingerprint.clone().unwrap_or_default();
    // A jar built once is copied into every release, so it is known by its fingerprint. A per-version
    // jar is rewritten when a hotfix joins its release, so it is known by its GitHub asset.
    let same_file = |p: &UploadRecord| {
        if target.per_version() {
            p.asset_id == asset_id
        } else {
            !fingerprint.is_empty() && p.fingerprint == fingerprint
        }
    };
    let action = if asset.is_null() {
        Action::Skip(format!("{file} is missing from {}", info.tag))
    } else {
        match &previous {
            None => Action::Upload,
            Some(p) if same_file(p) && p.game_versions == game_versions => Action::Done,
            Some(p) if same_file(p) && !target.per_version() => match store.platform.as_str() {
                "modrinth" => Action::Relist,
                other => Action::Skip(format!(
                    "{other} keeps the Minecraft versions it was given ({}), as it cannot change them; the next plugin version lists them all",
                    versions::human_list(&p.game_versions)
                )),
            },
            Some(p) if store.platform == "hangar" && p.id == version_number => {
                Action::Skip(format!("Hangar already has a version named {version_number}; set upload.hangar.version to name the new one differently"))
            }
            Some(_) => Action::Upload,
        }
    };
    Ok(Unit {
        store: store.clone(),
        target: target.id.clone(),
        key: key(store, target),
        home: info.tag.clone(),
        release_id: id(release),
        asset,
        file,
        fingerprint,
        game_versions,
        loaders,
        version_number,
        name,
        changelog: visible_notes(text(release, "body")),
        previous,
        action,
    })
}

// ----------------------------------------------------------------------------- requests

/// A multipart/form-data body.
pub struct Multipart {
    pub boundary: String,
    pub body: Vec<u8>,
}

impl Multipart {
    pub fn new(seed: &str) -> Self {
        let boundary = format!("versionloom-{}", &crate::jars::sha256(seed.as_bytes())[..24]);
        Multipart { boundary, body: Vec::new() }
    }

    pub fn part(&mut self, name: &str, file_name: Option<&str>, kind: &str, data: &[u8]) {
        let file = file_name.map(|f| format!("; filename=\"{}\"", f.replace('"', "_"))).unwrap_or_default();
        self.body.extend_from_slice(format!("--{}\r\nContent-Disposition: form-data; name=\"{name}\"{file}\r\nContent-Type: {kind}\r\n\r\n", self.boundary).as_bytes());
        self.body.extend_from_slice(data);
        self.body.extend_from_slice(b"\r\n");
    }

    pub fn finish(mut self) -> (String, Vec<u8>) {
        self.body.extend_from_slice(format!("--{}--\r\n", self.boundary).as_bytes());
        (format!("multipart/form-data; boundary={}", self.boundary), self.body)
    }
}

/// HTTP for the stores. Reads may be retried; anything that writes is sent once.
pub trait Http {
    fn send(&mut self, method: &str, url: &str, headers: &[(String, String)], body: Option<(String, Vec<u8>)>) -> Result<Vec<u8>>;
}

pub struct LiveHttp;

impl Http for LiveHttp {
    fn send(&mut self, method: &str, url: &str, headers: &[(String, String)], body: Option<(String, Vec<u8>)>) -> Result<Vec<u8>> {
        let mut all: Vec<(&str, &str)> = headers.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        if let Some((kind, _)) = &body {
            all.push(("Content-Type", kind));
        }
        let tries = if method == "GET" { 4 } else { 1 };
        crate::sources::request_tries(method, url, &all, body.as_ref().map(|(_, b)| b.as_slice()), 600, tries)
    }
}

fn base(var: &str, default: &str) -> String {
    std::env::var(var).ok().filter(|s| !s.is_empty()).unwrap_or_else(|| default.into()).trim_end_matches('/').to_string()
}

fn json_of(raw: &[u8]) -> Result<Value> {
    Ok(serde_json::from_slice(raw)?)
}

/// What a store needs for one jar, as JSON: shown by a dry run and sent for real.
pub fn describe(unit: &Unit) -> Value {
    let deps: Vec<Value> = unit
        .store
        .dependencies
        .iter()
        .filter(|d| d.targets.is_empty() || d.targets.contains(&unit.target))
        .map(|d| json!({"project": d.project, "type": d.kind}))
        .collect();
    json!({
        "store": unit.store.platform,
        "project": unit.store.project,
        "target": unit.target,
        "release": unit.home,
        "file": unit.file,
        "name": unit.name,
        "version_number": unit.version_number,
        "game_versions": unit.game_versions,
        "loaders": unit.loaders,
        "channel": unit.store.channel,
        "dependencies": deps,
        "action": match &unit.action {
            Action::Upload => "upload".to_string(),
            Action::Relist => "relist".to_string(),
            Action::Done => "done".to_string(),
            Action::Skip(_) => "skip".to_string(),
        },
    })
}

/// A store's client. Each sends one jar and answers with the id the store gave it.
pub struct Client<'a> {
    pub http: &'a mut dyn Http,
    pub token: String,
    modrinth_ids: BTreeMap<String, String>,
    curseforge_versions: Option<Vec<Value>>,
    curseforge_types: Option<Vec<Value>>,
    hangar_jwt: Option<String>,
}

impl<'a> Client<'a> {
    pub fn new(http: &'a mut dyn Http, token: &str) -> Self {
        Client { http, token: token.into(), modrinth_ids: BTreeMap::new(), curseforge_versions: None, curseforge_types: None, hangar_jwt: None }
    }

    pub fn send(&mut self, unit: &Unit, jar: &[u8]) -> Result<String> {
        match (unit.store.platform.as_str(), &unit.action) {
            ("modrinth", Action::Relist) => self.modrinth_relist(unit),
            ("modrinth", _) => self.modrinth(unit, jar),
            ("curseforge", _) => self.curseforge(unit, jar),
            ("hangar", _) => self.hangar(unit, jar),
            (other, _) => Err(fail!("unknown store {other}")),
        }
    }

    // ---- Modrinth

    fn modrinth_headers(&self) -> Vec<(String, String)> {
        vec![("Authorization".into(), self.token.clone()), ("Accept".into(), "application/json".into())]
    }

    fn modrinth_id(&mut self, project: &str) -> Result<String> {
        if let Some(id) = self.modrinth_ids.get(project) {
            return Ok(id.clone());
        }
        let url = format!("{}/project/{project}", base("MODRINTH_API_URL", "https://api.modrinth.com/v2"));
        let headers = self.modrinth_headers();
        let data = json_of(&self.http.send("GET", &url, &headers, None)?)?;
        let id = data["id"].as_str().ok_or_else(|| fail!("Modrinth has no project {project}"))?.to_string();
        self.modrinth_ids.insert(project.into(), id.clone());
        Ok(id)
    }

    fn modrinth(&mut self, unit: &Unit, jar: &[u8]) -> Result<String> {
        let project_id = self.modrinth_id(&unit.store.project)?;
        let mut dependencies = Vec::new();
        for d in unit.store.dependencies.iter().filter(|d| d.targets.is_empty() || d.targets.contains(&unit.target)) {
            dependencies.push(json!({"project_id": self.modrinth_id(&d.project)?, "dependency_type": d.kind}));
        }
        let data = json!({
            "name": unit.name,
            "version_number": unit.version_number,
            "changelog": unit.changelog,
            "dependencies": dependencies,
            "game_versions": unit.game_versions,
            "version_type": unit.store.channel,
            "loaders": unit.loaders,
            "featured": unit.store.featured,
            "status": "listed",
            "project_id": project_id,
            "file_parts": ["file"],
            "primary_file": "file",
        });
        let mut form = Multipart::new(&format!("{}{}", unit.key, unit.home));
        form.part("data", None, "application/json", serde_json::to_string(&data)?.as_bytes());
        form.part("file", Some(&unit.file), "application/java-archive", jar);
        let url = format!("{}/version", base("MODRINTH_API_URL", "https://api.modrinth.com/v2"));
        let headers = self.modrinth_headers();
        let answer = json_of(&self.http.send("POST", &url, &headers, Some(form.finish()))?)?;
        answer["id"].as_str().map(String::from).ok_or_else(|| fail!("Modrinth did not say which version it made"))
    }

    fn modrinth_relist(&mut self, unit: &Unit) -> Result<String> {
        let id = unit.previous.as_ref().map(|p| p.id.clone()).unwrap_or_default();
        let url = format!("{}/version/{id}", base("MODRINTH_API_URL", "https://api.modrinth.com/v2"));
        let body = serde_json::to_vec(&json!({"game_versions": unit.game_versions}))?;
        let headers = self.modrinth_headers();
        self.http.send("PATCH", &url, &headers, Some(("application/json".into(), body)))?;
        Ok(id)
    }

    // ---- CurseForge

    fn curseforge_headers(&self) -> Vec<(String, String)> {
        vec![("X-Api-Token".into(), self.token.clone()), ("Accept".into(), "application/json".into())]
    }

    /// CurseForge names Minecraft versions and loaders by number.
    fn curseforge_ids(&mut self, unit: &Unit) -> Result<(Vec<u64>, Vec<String>)> {
        let api = base("CURSEFORGE_API_URL", "https://minecraft.curseforge.com");
        let headers = self.curseforge_headers();
        if self.curseforge_types.is_none() {
            let types = json_of(&self.http.send("GET", &format!("{api}/api/game/version-types"), &headers, None)?)?;
            self.curseforge_types = Some(types.as_array().cloned().unwrap_or_default());
        }
        if self.curseforge_versions.is_none() {
            let list = json_of(&self.http.send("GET", &format!("{api}/api/game/versions"), &headers, None)?)?;
            self.curseforge_versions = Some(list.as_array().cloned().unwrap_or_default());
        }
        let types = self.curseforge_types.as_ref().unwrap();
        let list = self.curseforge_versions.as_ref().unwrap();
        Ok(curseforge_game_versions(types, list, &unit.game_versions, &unit.loaders))
    }

    fn curseforge(&mut self, unit: &Unit, jar: &[u8]) -> Result<String> {
        let (ids, missing) = self.curseforge_ids(unit)?;
        if ids.is_empty() || missing.len() == unit.game_versions.len() {
            return Err(fail!("CurseForge knows none of these Minecraft versions: {}", unit.game_versions.join(", ")));
        }
        let mut metadata = json!({
            "changelog": unit.changelog,
            "changelogType": "markdown",
            "displayName": unit.name,
            "gameVersions": ids,
            "releaseType": unit.store.channel,
        });
        let relations: Vec<Value> = unit
            .store
            .dependencies
            .iter()
            .filter(|d| d.targets.is_empty() || d.targets.contains(&unit.target))
            .map(|d| json!({"slug": d.project, "type": d.kind}))
            .collect();
        if !relations.is_empty() {
            metadata["relations"] = json!({"projects": relations});
        }
        let mut form = Multipart::new(&format!("{}{}", unit.key, unit.home));
        form.part("metadata", None, "application/json", serde_json::to_string(&metadata)?.as_bytes());
        form.part("file", Some(&unit.file), "application/java-archive", jar);
        let url = format!("{}/api/projects/{}/upload-file", base("CURSEFORGE_API_URL", "https://minecraft.curseforge.com"), unit.store.project);
        let headers = self.curseforge_headers();
        let answer = json_of(&self.http.send("POST", &url, &headers, Some(form.finish()))?)?;
        answer["id"].as_u64().map(|n| n.to_string()).ok_or_else(|| fail!("CurseForge did not say which file it made"))
    }

    // ---- Hangar

    fn hangar_jwt(&mut self) -> Result<String> {
        if let Some(jwt) = &self.hangar_jwt {
            return Ok(jwt.clone());
        }
        let url = format!("{}/authenticate?apiKey={}", base("HANGAR_API_URL", "https://hangar.papermc.io/api/v1"), self.token);
        let answer = json_of(&self.http.send("POST", &url, &[("Accept".into(), "application/json".into())], None)?)?;
        let jwt = answer["token"].as_str().ok_or_else(|| fail!("Hangar did not accept the API key"))?.to_string();
        self.hangar_jwt = Some(jwt.clone());
        Ok(jwt)
    }

    fn hangar(&mut self, unit: &Unit, jar: &[u8]) -> Result<String> {
        let (platform, versions) = hangar_platform(unit)?;
        let jwt = self.hangar_jwt()?;
        let plugins: Vec<Value> = unit
            .store
            .dependencies
            .iter()
            .filter(|d| d.targets.is_empty() || d.targets.contains(&unit.target))
            .map(|d| json!({"name": d.project, "required": d.kind == "required", "platform": platform}))
            .collect();
        let mut plugin_deps = serde_json::Map::new();
        if !plugins.is_empty() {
            plugin_deps.insert(platform.clone(), json!(plugins));
        }
        let mut platform_deps = serde_json::Map::new();
        platform_deps.insert(platform.clone(), json!(versions));
        let data = json!({
            "version": unit.version_number,
            "pluginDependencies": plugin_deps,
            "platformDependencies": platform_deps,
            "description": unit.changelog,
            "files": [{"platforms": [platform]}],
            "channel": unit.store.channel,
        });
        let mut form = Multipart::new(&format!("{}{}", unit.key, unit.home));
        form.part("versionUpload", None, "application/json", serde_json::to_string(&data)?.as_bytes());
        form.part("files", Some(&unit.file), "application/java-archive", jar);
        let url = format!("{}/projects/{}/upload", base("HANGAR_API_URL", "https://hangar.papermc.io/api/v1"), unit.store.project);
        let headers = vec![("Authorization".to_string(), jwt), ("Accept".to_string(), "application/json".to_string())];
        self.http.send("POST", &url, &headers, Some(form.finish()))?;
        Ok(unit.version_number.clone())
    }
}

/// Hangar's platform for a target, and the versions to list for it.
pub fn hangar_platform(unit: &Unit) -> Result<(String, Vec<String>)> {
    if unit.loaders.iter().any(|l| l == "velocity") {
        if unit.store.velocity_versions.is_empty() {
            return Err(fail!("upload.hangar.velocity_versions is needed for Velocity plugins, for example [\"3.4\"]"));
        }
        return Ok(("VELOCITY".into(), unit.store.velocity_versions.clone()));
    }
    Ok(("PAPER".into(), unit.game_versions.clone()))
}

/// CurseForge's numbers for the Minecraft versions and loaders, and the versions it does not know.
pub fn curseforge_game_versions(types: &[Value], list: &[Value], game_versions: &[String], loaders: &[String]) -> (Vec<u64>, Vec<String>) {
    let minecraft_types: BTreeSet<u64> = types
        .iter()
        .filter(|t| text(t, "slug").starts_with("minecraft-"))
        .filter_map(|t| t["id"].as_u64())
        .collect();
    let loader_types: BTreeSet<u64> = types.iter().filter(|t| text(t, "slug") == "modloader").filter_map(|t| t["id"].as_u64()).collect();
    let mut ids = Vec::new();
    let mut missing = Vec::new();
    for v in game_versions {
        match list.iter().find(|e| text(e, "name") == v && e["gameVersionTypeID"].as_u64().is_some_and(|t| minecraft_types.contains(&t))) {
            Some(e) => ids.push(e["id"].as_u64().unwrap_or(0)),
            None => missing.push(v.clone()),
        }
    }
    for loader in loaders {
        let wanted = match loader.as_str() {
            "fabric" => "Fabric",
            "quilt" => "Quilt",
            "forge" => "Forge",
            "neoforge" => "NeoForge",
            _ => continue,
        };
        if let Some(e) = list.iter().find(|e| text(e, "name") == wanted && e["gameVersionTypeID"].as_u64().is_some_and(|t| loader_types.contains(&t))) {
            ids.push(e["id"].as_u64().unwrap_or(0));
        }
    }
    (ids, missing)
}

/// The release info with this record added, written back into the release's notes.
pub fn with_record(body: &str, key: &str, record: UploadRecord) -> Option<String> {
    let mut info = extract(Some(body))?;
    info.uploads.insert(key.to_string(), record);
    Some(crate::model::embed(&visible_notes(body), &info))
}

/// How a run went.
#[derive(Debug, Default)]
pub struct Outcome {
    pub sent: usize,
    pub problems: Vec<String>,
}

/// Send every pending jar, store by store, and record what was sent in the releases' notes.
///
/// `token` gives a store's token, if there is one; `http` gives the connection to use. A store with
/// no token is skipped with a warning. A store that turns the token down is not asked again.
pub fn run(
    units: &[Unit],
    gh: &mut dyn crate::github::Repo,
    releases: &[Value],
    token: &dyn Fn(&str) -> Option<String>,
    http: &mut dyn Http,
    say: &mut dyn FnMut(&str),
) -> Result<Outcome> {
    let mut outcome = Outcome::default();
    let mut bodies: BTreeMap<u64, String> = releases.iter().map(|r| (id(r), text(r, "body").to_string())).collect();
    let mut platforms: Vec<String> = Vec::new();
    for u in units {
        if !platforms.contains(&u.store.platform) {
            platforms.push(u.store.platform.clone());
        }
    }
    for platform in platforms {
        let mine: Vec<&Unit> = units.iter().filter(|u| u.store.platform == platform).collect();
        let pending: Vec<&&Unit> = mine.iter().filter(|u| u.pending()).collect();
        let done = mine.iter().filter(|u| u.action == Action::Done).count();
        for u in mine.iter() {
            if let Action::Skip(reason) = &u.action {
                say(&format!("- {platform}: {} ({}) not sent: {reason}", u.file, u.home));
            }
        }
        if pending.is_empty() {
            say(&format!("- {platform}: up to date ({done} file(s) already there)"));
            continue;
        }
        let Some(key) = token(&platform) else {
            let warning = format!("{platform}: {} file(s) waiting, but there is no {} secret", pending.len(), token_name(&platform));
            say(&format!("- {warning}"));
            outcome.problems.push(warning);
            continue;
        };
        let mut client = Client::new(http, &key);
        for u in pending {
            let jar = match gh.download_asset(&u.asset) {
                Ok(j) => j,
                Err(e) => {
                    outcome.problems.push(format!("{}: {e}", u.key));
                    say(&format!("- {platform}: could not download {}: {e}", u.file));
                    continue;
                }
            };
            match client.send(u, &jar) {
                Ok(store_id) => {
                    let record = UploadRecord { id: store_id.clone(), asset_id: u.asset_id(), fingerprint: u.fingerprint.clone(), game_versions: u.game_versions.clone() };
                    let body = bodies.get(&u.release_id).cloned().unwrap_or_default();
                    let verb = if u.action == Action::Relist { "now lists" } else { "sent for" };
                    say(&format!("- {platform}: {} {verb} Minecraft {} ({store_id})", u.file, versions::human_list(&u.game_versions)));
                    outcome.sent += 1;
                    if let Some(new) = with_record(&body, &u.key, record) {
                        gh.edit_release(u.release_id, json!({"body": new}))?;
                        bodies.insert(u.release_id, new);
                    }
                }
                Err(e) => {
                    say(&format!("- {platform}: {} was not sent: {e}", u.file));
                    outcome.problems.push(format!("{}: {e}", u.key));
                    if matches!(e.status(), Some(401) | Some(403)) {
                        say(&format!("- {platform}: the token was turned down, so nothing more is sent there in this run"));
                        break;
                    }
                }
            }
        }
    }
    Ok(outcome)
}
