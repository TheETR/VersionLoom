// VersionLoom by TheETR (https://github.com/TheETR/VersionLoom). MIT License, see LICENSE.

//! End-to-end runs of plan -> build results -> publish against an in-memory GitHub.
mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use common::*;
use serde_json::{json, Value};
use versionloom::config::Config;
use versionloom::github::Repo;
use versionloom::model::extract;
use versionloom::plan::{expand_rebuild, plan_work, Candidate, WorkPlan};
use versionloom::platforms::availability;
use versionloom::publish::{Plan, Publisher, Summary, SUMS};
use versionloom::jars;

fn fabric_jar(mc: &str, code: &[u8]) -> Vec<u8> {
    let meta = mod_json(mc);
    jar(&[("fabric.mod.json", &meta), ("a/Mod.class", code)])
}

fn temp_dir() -> PathBuf {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("vl-test-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// One workflow run: check, then pretend the build jobs produced the given jars, then publish.
struct Run {
    cfg: Config,
    catalog: FakeCatalog,
    days: BTreeMap<String, i64>,
    plugin: String,
    plan: Option<Plan>,
    summary: Vec<String>,
}

impl Run {
    fn new(plugin: &str) -> Self {
        let mut cfg = config();
        cfg.version_value = plugin.into();
        Run { cfg, catalog: FakeCatalog::all(), days: BTreeMap::new(), plugin: plugin.into(), plan: None, summary: vec![] }
    }

    fn check(&mut self, gh: &mut FakeGitHub, minecraft: &[&str], rebuild: &[&str]) -> WorkPlan {
        let infos: Vec<_> = gh.releases(false).unwrap().iter().filter_map(|r| extract(r["body"].as_str())).collect();
        let current: Vec<_> = infos.into_iter().filter(|i| i.plugin_version == self.plugin).collect();
        let cands: Vec<Candidate> =
            minecraft.iter().map(|v| Candidate::new(v, Some(*self.days.get(*v).unwrap_or(&500)))).collect();
        let rebuild: BTreeSet<String> = rebuild.iter().map(|x| x.to_string()).collect();
        let (cfg, cat) = (&self.cfg, &mut self.catalog);
        let work = plan_work(cfg, &cands, &current, &rebuild, &mut |t, c| availability(cfg.target(t), &c.minecraft, c.days, cat)).unwrap();
        self.plan = Some(Plan {
            versionloom: versionloom::VERSION.into(),
            plugin_version: self.plugin.clone(),
            repository: REPO.into(),
            order: order(),
            releases: current.iter().map(|r| r.to_json()).collect(),
            rebuild: expand_rebuild(&current, &rebuild).into_iter().collect(),
            wants: work.wants.clone(),
            deferred: work.deferred.clone(),
            held: work.held.clone(),
            availability: work.availability.clone(),
            batches: vec![],
        });
        work
    }

    fn publish(&mut self, gh: &mut FakeGitHub, fabric: &[(&str, &[u8])], paper: &[u8], skip: &[&str], dry: bool) -> Summary {
        let plan = self.plan.clone().unwrap();
        let folder = temp_dir();
        let wanted_paper = plan.wants.values().any(|w| w.iter().any(|t| t == "paper"));
        if wanted_paper && !skip.contains(&"paper") {
            let data = jar(&[("plugin.yml", b"name: Example"), ("p/Plugin.class", paper)]);
            std::fs::write(folder.join("paper-all.jar"), &data).unwrap();
            let fp = jars::fingerprint(&data, &s(&["META-INF/MANIFEST.MF"])).unwrap();
            result(&folder, "paper", None, Some("paper-all.jar"), Some(fp), json!({}));
        }
        let code: BTreeMap<&str, &[u8]> = fabric.iter().cloned().collect();
        for (mc, wants) in &plan.wants {
            if !wants.iter().any(|t| t == "fabric") || skip.contains(&mc.as_str()) {
                continue;
            }
            let Some(c) = code.get(mc.as_str()) else {
                result(&folder, "fabric", Some(mc), None, None, json!({}));
                continue;
            };
            let data = fabric_jar(mc, c);
            let name = format!("fabric-{mc}.jar");
            std::fs::write(folder.join(&name), &data).unwrap();
            let fp = jars::fingerprint(&data, &s(&["META-INF/MANIFEST.MF", "fabric.mod.json"])).unwrap();
            result(&folder, "fabric", Some(mc), Some(&name), Some(fp),
                json!({"fabric_loader": "0.18.6", "fabric_api": format!("0.1+{mc}"), "java": "21"}));
        }
        let mut lines = Vec::new();
        let out = {
            let mut say = |l: &str| lines.push(l.to_string());
            Publisher::new(&self.cfg, gh, dry, &mut say).run(&plan, Some(&folder)).unwrap()
        };
        self.summary = lines;
        std::fs::remove_dir_all(&folder).ok();
        out
    }

    fn go(&mut self, gh: &mut FakeGitHub, fabric: &[(&str, &[u8])]) -> Summary {
        self.publish(gh, fabric, b"paper-v1", &[], false)
    }
}

fn result(folder: &std::path::Path, target: &str, mc: Option<&str>, jar: Option<&str>, fp: Option<String>, values: Value) {
    let data = json!({"target": target, "minecraft": mc, "status": if jar.is_some() {"built"} else {"failed"},
        "fingerprint": fp, "jar": jar, "values": values,
        "reason": if jar.is_some() { Value::Null } else { json!("the build command exited with code 1") }});
    std::fs::write(folder.join(format!("{target}-{}.result.json", mc.unwrap_or("all"))), data.to_string()).unwrap();
}

fn titles(gh: &mut FakeGitHub) -> Vec<(String, String)> {
    let mut t: Vec<(String, String)> = gh
        .releases(false)
        .unwrap()
        .iter()
        .map(|r| (r["tag_name"].as_str().unwrap().to_string(), r["name"].as_str().unwrap().to_string()))
        .collect();
    t.sort();
    t
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

fn meta(gh: &FakeGitHub, tag: &str, name: &str) -> Value {
    serde_json::from_slice(&jars::read_entry(&gh.asset_bytes(tag, name), "fabric.mod.json").unwrap()).unwrap()
}

const FIRST: [&str; 6] = ["1.13", "1.13.1", "1.14.4", "1.20.5", "1.20.6", "1.21"];

fn first_run() -> (FakeGitHub, Run, Summary) {
    let mut gh = FakeGitHub::new();
    let mut run = Run::new("1.1.0");
    run.check(&mut gh, &FIRST, &[]);
    let out = run.go(&mut gh, &[("1.14.4", b"java8"), ("1.20.5", b"j21"), ("1.20.6", b"j21"), ("1.21", b"new")]);
    (gh, run, out)
}

#[test]
fn releases_grouped_by_identical_files() {
    let (mut gh, _, out) = first_run();
    assert_eq!(
        titles(&mut gh),
        pairs(&[
            ("v1.1.0-mc1.13", "Example v1.1.0, MC 1.13–1.13.1 (latest)"),
            ("v1.1.0-mc1.14.4", "Example v1.1.0, MC 1.14.4 (latest)"),
            ("v1.1.0-mc1.20.5", "Example v1.1.0, MC 1.20.5–1.20.6 (latest)"),
            ("v1.1.0-mc1.21", "Example v1.1.0, MC 1.21 (latest)"),
        ])
    );
    assert!(out.problems.is_empty(), "{:?}", out.problems);
}

#[test]
fn files_and_checksums() {
    let (gh, _, _) = first_run();
    assert_eq!(gh.asset_names("v1.1.0-mc1.13"), s(&["Example-1.1.0-paper-mc1.13-1.13.1.jar", SUMS]));
    assert_eq!(
        gh.asset_names("v1.1.0-mc1.20.5"),
        s(&["Example-1.1.0-fabric-mc1.20.5-1.20.6.jar", "Example-1.1.0-paper-mc1.20.5-1.20.6.jar", SUMS])
    );
    let sums = String::from_utf8(gh.asset_bytes("v1.1.0-mc1.20.5", SUMS)).unwrap();
    for name in gh.asset_names("v1.1.0-mc1.20.5") {
        if name != SUMS {
            assert!(sums.contains(&format!("{}  {name}", jars::sha256(&gh.asset_bytes("v1.1.0-mc1.20.5", &name)))));
        }
    }
}

#[test]
fn shared_fabric_jar_names_every_version() {
    let (gh, _, _) = first_run();
    let data = meta(&gh, "v1.1.0-mc1.20.5", "Example-1.1.0-fabric-mc1.20.5-1.20.6.jar");
    assert_eq!(data["depends"]["minecraft"], json!(["1.20.5", "1.20.6"]));
}

#[test]
fn releases_are_published_only_after_their_files() {
    let (gh, _, _) = first_run();
    let log: Vec<Vec<&str>> =
        gh.log.iter().map(|e| e.split(' ').collect::<Vec<_>>()).filter(|e| e[1] == "v1.1.0-mc1.21").collect();
    assert_eq!(log[0][0], "create");
    let published = log.iter().position(|e| e[0] == "edit" && e[2].contains("draft")).unwrap();
    assert!(log[1..published].iter().all(|e| e[0] == "upload"), "{log:?}");
    assert!(published > 1);
    assert_eq!(gh.by_tag("v1.1.0-mc1.21")["draft"], false);
}

#[test]
fn latest_is_the_newest_minecraft_version() {
    let (gh, _, _) = first_run();
    assert_eq!(gh.latest.as_deref(), Some("v1.1.0-mc1.21"));
}

#[test]
fn second_run_has_nothing_to_do() {
    let (mut gh, mut run, _) = first_run();
    assert!(run.check(&mut gh, &FIRST, &[]).wants.is_empty());
    let before = gh.writes();
    run.go(&mut gh, &[]);
    assert_eq!(gh.log[before..].to_vec(), Vec::<String>::new());
}

fn later() -> (FakeGitHub, Run) {
    let mut gh = FakeGitHub::new();
    let mut run = Run::new("1.1.0");
    run.check(&mut gh, &["1.20.6", "1.21"], &[]);
    run.go(&mut gh, &[("1.20.6", b"old"), ("1.21", b"same")]);
    (gh, run)
}

#[test]
fn hotfix_with_same_code_extends_the_release() {
    let (mut gh, mut run) = later();
    run.check(&mut gh, &["1.20.6", "1.21", "1.21.1"], &[]);
    run.go(&mut gh, &[("1.21.1", b"same")]);
    assert!(titles(&mut gh).contains(&("v1.1.0-mc1.21".into(), "Example v1.1.0, MC 1.21–1.21.1 (latest)".into())));
    assert_eq!(
        gh.asset_names("v1.1.0-mc1.21"),
        s(&["Example-1.1.0-fabric-mc1.21-1.21.1.jar", "Example-1.1.0-paper-mc1.21-1.21.1.jar", SUMS])
    );
    let data = meta(&gh, "v1.1.0-mc1.21", "Example-1.1.0-fabric-mc1.21-1.21.1.jar");
    assert_eq!(data["depends"]["minecraft"], json!(["1.21", "1.21.1"]));
    assert!(gh.log.contains(&"rename v1.1.0-mc1.21 Example-1.1.0-paper-mc1.21.jar Example-1.1.0-paper-mc1.21-1.21.1.jar".into()), "{:?}", gh.log);
    let info = extract(gh.by_tag("v1.1.0-mc1.21")["body"].as_str()).unwrap();
    assert_eq!(info.minecraft_versions, s(&["1.21", "1.21.1"]));
    assert_eq!(gh.latest.as_deref(), Some("v1.1.0-mc1.21"));
}

#[test]
fn hotfix_with_other_code_gets_its_own_release() {
    let (mut gh, mut run) = later();
    run.check(&mut gh, &["1.20.6", "1.21", "1.21.1"], &[]);
    run.go(&mut gh, &[("1.21.1", b"changed")]);
    assert!(titles(&mut gh).contains(&("v1.1.0-mc1.21.1".into(), "Example v1.1.0, MC 1.21.1 (latest)".into())));
    assert_eq!(gh.latest.as_deref(), Some("v1.1.0-mc1.21.1"));
}

#[test]
fn a_gap_in_minecraft_versions_is_never_spanned() {
    let (mut gh, mut run) = later();
    run.check(&mut gh, &["1.20.6", "1.21", "1.21.3"], &[]);
    run.go(&mut gh, &[("1.21.3", b"same")]);
    assert!(titles(&mut gh).contains(&("v1.1.0-mc1.21.3".into(), "Example v1.1.0, MC 1.21.3 (latest)".into())));
}

#[test]
fn new_plugin_version_rebuilds_and_old_ones_stop_saying_latest() {
    let (mut gh, _) = later();
    let mut bump = Run::new("1.2.0");
    let work = bump.check(&mut gh, &["1.20.6", "1.21"], &[]);
    assert_eq!(work.touched(), s(&["1.20.6", "1.21"]));
    bump.publish(&mut gh, &[("1.20.6", b"v2-old"), ("1.21", b"v2-new")], b"paper-v2", &[], false);
    assert_eq!(
        titles(&mut gh),
        pairs(&[
            ("v1.1.0-mc1.20.6", "Example v1.1.0, MC 1.20.6"),
            ("v1.1.0-mc1.21", "Example v1.1.0, MC 1.21"),
            ("v1.2.0-mc1.20.6", "Example v1.2.0, MC 1.20.6 (latest)"),
            ("v1.2.0-mc1.21", "Example v1.2.0, MC 1.21 (latest)"),
        ])
    );
    assert!(gh.by_tag("v1.1.0-mc1.21")["body"].as_str().unwrap().contains("A newer version, v1.2.0, is out"));
    assert_eq!(gh.latest.as_deref(), Some("v1.2.0-mc1.21"));
}

#[test]
fn rebuild_that_splits_a_release_changes_nothing() {
    let (mut gh, mut run) = later();
    run.check(&mut gh, &["1.20.6", "1.21", "1.21.1"], &[]);
    run.go(&mut gh, &[("1.21.1", b"same")]);
    let before = gh.by_tag("v1.1.0-mc1.21")["body"].clone();
    run.check(&mut gh, &["1.20.6", "1.21", "1.21.1"], &["1.21"]);
    let out = run.go(&mut gh, &[("1.21", b"x"), ("1.21.1", b"y")]);
    assert_eq!(out.problems.len(), 1, "{:?}", out.problems);
    assert!(out.problems[0].contains("no longer compile to the same code"));
    assert_eq!(gh.by_tag("v1.1.0-mc1.21")["body"], before);
}

#[test]
fn build_that_did_not_report_back_is_held_for_next_run() {
    let mut gh = FakeGitHub::new();
    let mut run = Run::new("1.1.0");
    run.check(&mut gh, &["1.21", "1.21.1"], &[]);
    let out = run.publish(&mut gh, &[("1.21", b"a"), ("1.21.1", b"a")], b"paper-v1", &["1.21.1"], false);
    assert_eq!(out.held, s(&["1.21.1"]));
    assert_eq!(titles(&mut gh).iter().map(|t| t.0.clone()).collect::<Vec<_>>(), s(&["v1.1.0-mc1.21"]));
    let work = run.check(&mut gh, &["1.21", "1.21.1"], &[]);
    assert_eq!(work.wants.get("1.21.1"), Some(&s(&["paper", "fabric"])));
    assert_eq!(work.wants.len(), 1);
    run.go(&mut gh, &[("1.21.1", b"a")]);
    assert_eq!(titles(&mut gh), pairs(&[("v1.1.0-mc1.21", "Example v1.1.0, MC 1.21–1.21.1 (latest)")]));
}

#[test]
fn failed_paper_build_publishes_nothing_that_needs_it() {
    let mut gh = FakeGitHub::new();
    let mut run = Run::new("1.1.0");
    run.check(&mut gh, &["1.21"], &[]);
    let out = run.publish(&mut gh, &[("1.21", b"a")], b"paper-v1", &["paper"], false);
    assert_eq!(out.held, s(&["1.21"]));
    assert!(gh.releases(true).unwrap().is_empty());
}

#[test]
fn failed_fabric_build_gets_a_paper_release() {
    let mut gh = FakeGitHub::new();
    let mut run = Run::new("1.1.0");
    run.check(&mut gh, &["1.21", "1.21.1"], &[]);
    run.go(&mut gh, &[("1.21", b"a")]);
    assert_eq!(titles(&mut gh).iter().map(|t| t.0.clone()).collect::<Vec<_>>(), s(&["v1.1.0-mc1.21", "v1.1.0-mc1.21.1"]));
    assert!(gh.by_tag("v1.1.0-mc1.21.1")["body"].as_str().unwrap().contains("its build failed"));
    assert!(run.check(&mut gh, &["1.21", "1.21.1"], &[]).wants.is_empty());
}

#[test]
fn version_where_nothing_built_gets_no_release_and_is_tried_again() {
    let mut gh = FakeGitHub::new();
    let mut run = Run::new("1.1.0");
    run.catalog.paper.remove("1.21.1");
    run.check(&mut gh, &["1.21", "1.21.1"], &[]);
    let out = run.go(&mut gh, &[("1.21", b"a")]);
    assert_eq!(out.nothing_built, s(&["1.21.1"]));
    assert_eq!(gh.releases(true).unwrap().len(), 1);
    assert!(run.summary.iter().any(|l| l.contains("no jar was built")));
    assert_eq!(run.check(&mut gh, &["1.21", "1.21.1"], &[]).wants.keys().cloned().collect::<Vec<_>>(), s(&["1.21.1"]));
}

#[test]
fn draft_left_by_an_interrupted_run_is_finished() {
    let mut gh = FakeGitHub::new();
    let mut run = Run::new("1.1.0");
    run.check(&mut gh, &["1.21"], &[]);
    gh.add_release("v1.1.0-mc1.21", "half done", "", &[("Example-1.1.0-paper-mc1.21.jar", b"stale")], true);
    run.go(&mut gh, &[("1.21", b"a")]);
    assert_eq!(gh.data.len(), 1);
    assert_eq!(gh.data[0]["draft"], false);
    assert_eq!(gh.asset_names("v1.1.0-mc1.21"), s(&["Example-1.1.0-fabric-mc1.21.jar", "Example-1.1.0-paper-mc1.21.jar", SUMS]));
    assert_ne!(gh.asset_bytes("v1.1.0-mc1.21", "Example-1.1.0-paper-mc1.21.jar"), b"stale");
}

#[test]
fn late_fabric_api_fills_in_the_release() {
    let mut gh = FakeGitHub::new();
    let mut run = Run::new("1.1.0");
    run.catalog = FakeCatalog::all().fabric(&[]);
    run.check(&mut gh, &["26.2"], &[]);
    run.go(&mut gh, &[]);
    assert!(gh.by_tag("v1.1.0-mc26.2")["body"].as_str().unwrap().contains("Fabric API is not out"));
    run.catalog = FakeCatalog::all().fabric(&[("26.2", "0.1+26.2")]);
    let work = run.check(&mut gh, &["26.2"], &[]);
    assert_eq!(work.wants.get("26.2"), Some(&s(&["fabric"])));
    run.go(&mut gh, &[("26.2", b"x")]);
    assert_eq!(gh.asset_names("v1.1.0-mc26.2"), s(&["Example-1.1.0-fabric-mc26.2.jar", "Example-1.1.0-paper-mc26.2.jar", SUMS]));
}

#[test]
fn dry_run_changes_nothing() {
    let mut gh = FakeGitHub::new();
    let mut run = Run::new("1.1.0");
    run.check(&mut gh, &["1.21", "1.21.1"], &[]);
    run.publish(&mut gh, &[("1.21", b"a"), ("1.21.1", b"a")], b"paper-v1", &[], true);
    assert!(gh.log.is_empty(), "{:?}", gh.log);
    assert!(run.summary.iter().any(|l| l.contains("Create **Example v1.1.0, MC 1.21–1.21.1 (latest)**")), "{:?}", run.summary);
}

#[test]
fn old_releases_without_a_marker_are_left_alone() {
    let mut gh = FakeGitHub::new();
    gh.add_release("v1.0.0-mc26.2", "Old", "old notes", &[("old.jar", b"1")], false);
    let mut run = Run::new("1.1.0");
    run.check(&mut gh, &["26.2"], &[]);
    run.go(&mut gh, &[("26.2", b"x")]);
    let old = gh.by_tag("v1.0.0-mc26.2");
    assert_eq!((old["name"].as_str(), old["body"].as_str()), (Some("Old"), Some("old notes")));
    assert_eq!(gh.asset_names("v1.0.0-mc26.2"), s(&["old.jar"]));
}
