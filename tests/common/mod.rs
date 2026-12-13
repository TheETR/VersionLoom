// VersionLoom by TheETR (https://github.com/TheETR/VersionLoom). MIT License, see LICENSE.

#![allow(dead_code)]
//! Shared test data: a ConfigStackMC-like project, made-up catalogs and an in-memory GitHub.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::{json, Value};
use versionloom::config::{parse_str, Config};
use versionloom::github::Repo;
use versionloom::model::{ReleaseInfo, TargetState};
use versionloom::platforms::Catalog;
use versionloom::{versions, Result};

pub const REPO: &str = "TheETR/Example";

pub const CONFIG: &str = r#"
name = "Example"
[version]
value = "1.1.0"
[minecraft]
minimum = "1.13"
[[note]]
when = "<1.20.5"
text = "Before 1.20.5 a slot holds at most 64 items."

[[target]]
id = "paper"
platform = "paper"
build = "once"
label = "Paper server"
install_to = "plugins/"
loaders = ["paper", "spigot"]
minimum = "1.13"
jdk = 21
command = "make paper"
artifact = "paper/*.jar"
requirements = "Works on servers from 1.13 up."

[[target]]
id = "fabric"
platform = "fabric"
build = "per-version"
label = "Fabric"
install_to = "mods/"
loaders = ["fabric"]
minimum = "1.14.4"
wait_days = 14
jdk = "game"
jdk_min = 21
command = "make {{project}} MC={{minecraft}} API={{fabric_api}} JAVA={{java}}"
artifact = "{{project}}/*.jar"
patch = "fabric.mod.json"
requirements = "Needs Fabric Loader {{fabric_loader}} and Java {{java}}."
[[target.variant]]
when = ">=26.1"
project = "fabric"
[[target.variant]]
when = "<26.1"
project = "fabric-legacy"
"#;

pub fn config() -> Config {
    parse_str(CONFIG, Path::new(".")).unwrap()
}

pub fn config_with(extra_top: &str) -> Result<Config> {
    parse_str(&format!("{CONFIG}\n{extra_top}"), Path::new("."))
}

pub const ORDER: [&str; 17] = [
    "1.13", "1.13.1", "1.13.2", "1.14", "1.14.4", "1.20.4", "1.20.5", "1.20.6", "1.21", "1.21.1", "1.21.2", "1.21.3",
    "26.1", "26.1.1", "26.1.2", "26.2", "26.2.1",
];

pub fn order() -> Vec<String> {
    ORDER.iter().map(|s| s.to_string()).collect()
}

pub fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

pub struct FakeCatalog {
    pub paper: BTreeSet<String>,
    pub fabric: BTreeMap<String, String>,
    pub games: BTreeSet<String>,
    pub neoforge: BTreeMap<String, (String, bool)>,
    pub forge: BTreeMap<String, String>,
    pub quilt: BTreeSet<String>,
    pub asked: Vec<(String, String)>,
}

impl FakeCatalog {
    pub fn all() -> Self {
        FakeCatalog {
            paper: order().into_iter().collect(),
            fabric: order().into_iter().map(|v| (v.clone(), format!("0.1+{v}"))).collect(),
            games: order().into_iter().collect(),
            neoforge: order().into_iter().map(|v| (v.clone(), (format!("nf-{v}"), false))).collect(),
            forge: order().into_iter().map(|v| (v.clone(), format!("forge-{v}"))).collect(),
            quilt: order().into_iter().collect(),
            asked: vec![],
        }
    }

    pub fn paper(mut self, list: &[&str]) -> Self {
        self.paper = list.iter().map(|s| s.to_string()).collect();
        self
    }

    pub fn fabric(mut self, list: &[(&str, &str)]) -> Self {
        self.fabric = list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        self
    }
}

impl Catalog for FakeCatalog {
    fn paper_available(&mut self, minecraft: &str) -> Result<bool> {
        self.asked.push(("paper".into(), minecraft.into()));
        Ok(self.paper.contains(minecraft))
    }
    fn fabric_api(&mut self, minecraft: &str) -> Result<Option<String>> {
        Ok(self.fabric.get(minecraft).cloned())
    }
    fn fabric_game(&mut self, minecraft: &str) -> Result<bool> {
        Ok(self.games.contains(minecraft))
    }
    fn fabric_loader(&mut self) -> Result<String> {
        Ok("0.18.6".into())
    }
    fn neoforge(&mut self, minecraft: &str) -> Result<Option<(String, bool)>> {
        Ok(self.neoforge.get(minecraft).cloned())
    }
    fn forge(&mut self, minecraft: &str) -> Result<Option<String>> {
        Ok(self.forge.get(minecraft).cloned())
    }
    fn quilt_game(&mut self, minecraft: &str) -> Result<bool> {
        Ok(self.quilt.contains(minecraft))
    }
    fn quilt_loader(&mut self) -> Result<String> {
        Ok("0.29.2".into())
    }
}

pub struct Rel<'a> {
    pub paper: &'a str,
    pub fabric: &'a str,
    pub fp: &'a str,
    pub plugin: &'a str,
}

impl Default for Rel<'_> {
    fn default() -> Self {
        Rel { paper: "built", fabric: "built", fp: "same", plugin: "1.1.0" }
    }
}

pub fn release(list: &[&str]) -> ReleaseInfo {
    release_with(list, Rel::default())
}

pub fn release_with(list: &[&str], r: Rel) -> ReleaseInfo {
    let ordered = versions::sort(list);
    let label = versions::range_label(&ordered);
    let plugin = r.plugin;
    let mut targets = BTreeMap::new();
    let built = r.paper == "built";
    targets.insert(
        "paper".to_string(),
        TargetState {
            status: r.paper.into(),
            fingerprint: built.then(|| "paperfp".into()),
            asset: built.then(|| format!("Example-{plugin}-paper-mc{label}.jar")),
            loaders: if built { s(&["paper", "spigot"]) } else { vec![] },
            ..Default::default()
        },
    );
    let built = r.fabric == "built";
    targets.insert(
        "fabric".to_string(),
        TargetState {
            status: r.fabric.into(),
            fingerprint: built.then(|| r.fp.into()),
            asset: built.then(|| format!("Example-{plugin}-fabric-mc{label}.jar")),
            loaders: if built { s(&["fabric"]) } else { vec![] },
            values: if built {
                [("fabric_loader", "0.18.6"), ("java", "21")].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
            } else {
                Default::default()
            },
            ..Default::default()
        },
    );
    ReleaseInfo {
        name: "Example".into(),
        plugin_version: plugin.into(),
        tag: format!("v{plugin}-mc{}", ordered[0]),
        version_number: format!("{plugin}+mc{}", ordered[0]),
        minecraft_versions: ordered,
        targets,
        uploads: Default::default(),
    }
}

pub fn jar(files: &[(&str, &[u8])]) -> Vec<u8> {
    versionloom::jars::make_jar(files)
}

pub fn mod_json(mc: &str) -> Vec<u8> {
    serde_json::to_vec(&json!({"id": "example", "description": format!("Example for Minecraft {mc}."),
        "depends": {"minecraft": mc, "fabric-lifecycle-events-v1": "*"}}))
    .unwrap()
}

/// Releases kept in memory, with the same shapes the REST API returns.
pub struct FakeGitHub {
    pub data: Vec<Value>,
    pub blobs: BTreeMap<u64, Vec<u8>>,
    pub latest: Option<String>,
    pub next_id: u64,
    pub log: Vec<String>,
    pub files: BTreeMap<String, (String, Vec<u8>)>,
}

impl FakeGitHub {
    pub fn new() -> Self {
        FakeGitHub { data: vec![], blobs: BTreeMap::new(), latest: None, next_id: 1000, log: vec![], files: BTreeMap::new() }
    }

    fn new_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    fn asset(&mut self, name: &str, data: &[u8]) -> Value {
        let id = self.new_id();
        self.blobs.insert(id, data.to_vec());
        json!({"id": id, "name": name, "url": format!("https://api/assets/{id}"),
               "browser_download_url": format!("https://dl/{name}"),
               "digest": format!("sha256:{}", versionloom::jars::sha256(data))})
    }

    pub fn add_release(&mut self, tag: &str, name: &str, body: &str, assets: &[(&str, &[u8])], draft: bool) -> Value {
        let id = self.new_id();
        let list: Vec<Value> = assets.iter().map(|(n, d)| self.asset(n, d)).collect();
        let release = json!({"id": id, "tag_name": tag, "name": name, "body": body, "draft": draft,
            "created_at": "2026-01-01T00:00:00Z", "assets": list, "upload_url": "https://uploads/x{?name}",
            "html_url": format!("https://github.com/{REPO}/releases/tag/{tag}")});
        self.data.push(release.clone());
        release
    }

    fn find(&mut self, id: u64) -> &mut Value {
        self.data.iter_mut().find(|r| r["id"] == id).unwrap()
    }

    pub fn by_tag(&self, tag: &str) -> &Value {
        self.data.iter().find(|r| r["tag_name"] == tag).unwrap_or_else(|| panic!("no release {tag}"))
    }

    pub fn asset_names(&self, tag: &str) -> Vec<String> {
        let mut names: Vec<String> =
            self.by_tag(tag)["assets"].as_array().unwrap().iter().map(|a| a["name"].as_str().unwrap().to_string()).collect();
        names.sort();
        names
    }

    pub fn asset_bytes(&self, tag: &str, name: &str) -> Vec<u8> {
        let a = self.by_tag(tag)["assets"].as_array().unwrap().iter().find(|a| a["name"] == name).unwrap().clone();
        self.blobs[&a["id"].as_u64().unwrap()].clone()
    }

    pub fn tags(&self) -> Vec<String> {
        let mut t: Vec<String> = self.data.iter().map(|r| r["tag_name"].as_str().unwrap().to_string()).collect();
        t.sort();
        t
    }

    pub fn writes(&self) -> usize {
        self.log.len()
    }
}

impl Repo for FakeGitHub {
    fn file(&mut self, path: &str) -> Result<Option<(String, Vec<u8>)>> {
        Ok(self.files.get(path).cloned())
    }
    fn put_file(&mut self, path: &str, content: &[u8], sha: &str, message: &str) -> Result<()> {
        assert_eq!(self.files[path].0, sha, "stale sha");
        self.log.push(format!("commit {path} {message}"));
        let next = format!("sha{}", self.new_id());
        self.files.insert(path.into(), (next, content.to_vec()));
        Ok(())
    }
    fn repository(&self) -> &str {
        REPO
    }
    fn has_token(&self) -> bool {
        true
    }
    fn calls(&self) -> usize {
        0
    }
    fn releases(&mut self, include_drafts: bool) -> Result<Vec<Value>> {
        Ok(self.data.iter().filter(|r| include_drafts || r["draft"] != true).cloned().collect())
    }
    fn latest_tag(&mut self) -> Result<Option<String>> {
        Ok(self.latest.clone())
    }
    fn tag_exists(&mut self, tag: &str) -> Result<bool> {
        Ok(self.data.iter().any(|r| r["tag_name"] == tag && r["draft"] != true))
    }
    fn download_asset(&mut self, asset: &Value) -> Result<Vec<u8>> {
        Ok(self.blobs[&asset["id"].as_u64().unwrap()].clone())
    }
    fn create_release(&mut self, tag: &str, _target: &str, name: &str, body: &str) -> Result<Value> {
        self.log.push(format!("create {tag}"));
        Ok(self.add_release(tag, name, body, &[], true))
    }
    fn edit_release(&mut self, id: u64, fields: Value) -> Result<Value> {
        let mut keys: Vec<String> = fields.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        let tag = self.find(id)["tag_name"].as_str().unwrap().to_string();
        self.log.push(format!("edit {tag} {}", keys.join(",")));
        if fields["make_latest"] == "true" {
            self.latest = Some(tag);
        }
        let release = self.find(id);
        for (k, v) in fields.as_object().unwrap() {
            if k != "make_latest" {
                release[k] = v.clone();
            }
        }
        Ok(release.clone())
    }
    fn upload_asset(&mut self, release: &Value, path: &Path, name: &str) -> Result<Value> {
        let id = release["id"].as_u64().unwrap();
        let exists = self.find(id)["assets"].as_array().unwrap().iter().any(|a| a["name"] == name);
        assert!(!exists, "{name} uploaded twice");
        let data = std::fs::read(path).unwrap();
        let asset = self.asset(name, &data);
        let target = self.find(id);
        target["assets"].as_array_mut().unwrap().push(asset.clone());
        let tag = target["tag_name"].as_str().unwrap().to_string();
        self.log.push(format!("upload {tag} {name}"));
        Ok(asset)
    }
    fn rename_asset(&mut self, id: u64, name: &str) -> Result<Value> {
        for release in self.data.iter_mut() {
            let tag = release["tag_name"].as_str().unwrap().to_string();
            for asset in release["assets"].as_array_mut().unwrap() {
                if asset["id"] == id {
                    self.log.push(format!("rename {tag} {} {name}", asset["name"].as_str().unwrap()));
                    asset["name"] = json!(name);
                    return Ok(asset.clone());
                }
            }
        }
        panic!("no asset {id}")
    }
    fn delete_asset(&mut self, id: u64) -> Result<()> {
        for release in self.data.iter_mut() {
            let tag = release["tag_name"].as_str().unwrap().to_string();
            let list = release["assets"].as_array_mut().unwrap();
            if let Some(pos) = list.iter().position(|a| a["id"] == id) {
                let a = list.remove(pos);
                self.log.push(format!("delete {tag} {}", a["name"].as_str().unwrap()));
                return Ok(());
            }
        }
        panic!("no asset {id}")
    }
}
