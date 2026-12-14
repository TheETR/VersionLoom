// VersionLoom by TheETR (https://github.com/TheETR/VersionLoom). MIT License, see LICENSE.

//! Server tests ([smoke]): which servers a job starts, how a log is judged, and starting a stand-in
//! server program that behaves like Paper or Fabric.

mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use common::*;
use versionloom::config::Smoke;
use versionloom::group::BuildResult;
use versionloom::plan::{batches, plan_work, Candidate};
use versionloom::platforms::availability;
use versionloom::smoke::{self, Outcome, Prepared};

const SMOKE: &str = "[smoke]\neula = true";

fn java(v: &str) -> Option<u32> {
    match v {
        "1.20.4" => Some(17),
        "26.1" => Some(25),
        _ => Some(21),
    }
}

fn jobs(extra: &str, list: &[&str]) -> Vec<versionloom::plan::Batch> {
    let c = config_with(extra).unwrap();
    let cands: Vec<Candidate> = list.iter().map(|v| Candidate::new(v, Some(500))).collect();
    let mut cat = FakeCatalog::all();
    let w = plan_work(&c, &cands, &[], &BTreeSet::new(), &mut |t, cand| availability(c.target(t), &cand.minecraft, cand.days, &mut cat)).unwrap();
    batches(&c, &w, &mut |v| Ok(java(v))).unwrap()
}

#[test]
fn eula_must_be_accepted_and_mistakes_are_reported() {
    let error = |extra: &str| config_with(extra).unwrap_err().to_string();
    assert!(error("[smoke]").contains("smoke.eula must be true"));
    assert!(error("[smoke]\neula = true\ntargets = [\"nope\"]").contains("smoke.targets names nope"));
    assert!(error("[smoke]\neula = true\nparallel = 20").contains("between 1 and 8"));
    assert!(error("[smoke]\neula = true\nmemory = \"lots\"").contains("2G"));
    assert!(error("[smoke]\neula = true\nwhen = \"newest\"").contains("smoke.when"));
    assert!(error("[smoke]\neula = true\nport = 1").contains("unknown keys: port"));
    let c = config_with(SMOKE).unwrap();
    let s = c.smoke.unwrap();
    assert_eq!((s.timeout, s.parallel, s.memory.as_str(), s.block), (300, 2, "2G", true));
    assert!(config().smoke.is_none());
}

#[test]
fn a_velocity_target_has_no_test_server_yet() {
    let text = format!("{CONFIG}\n[[target]]\nid = \"proxy\"\nplatform = \"velocity\"\nbuild = \"once\"\ncommand = \"x\"\nartifact = \"x.jar\"\n[smoke]\neula = true\ntargets = [\"proxy\"]");
    let error = versionloom::config::parse_str(&text, Path::new(".")).unwrap_err().to_string();
    assert!(error.contains("no test server for target proxy yet"), "{error}");
}

#[test]
fn each_new_version_gets_a_server_on_its_own_java() {
    let list = ["1.20.4", "1.20.5", "1.21.1"];
    let plain = jobs("", &list);
    assert!(plain.iter().all(|b| b.smoke.is_empty()));
    let with = jobs(SMOKE, &list);
    // The Paper jar is built once and started on every version it is new for.
    let paper = with.iter().find(|b| b.target == "paper").unwrap();
    let runs: Vec<(String, u32)> = paper.smoke.iter().map(|r| (r.minecraft.clone(), r.java)).collect();
    assert_eq!(runs, vec![("1.20.4".into(), 17), ("1.20.5".into(), 21), ("1.21.1".into(), 21)]);
    // Java 17 is installed too, before the JDK that runs the build (the last line becomes JAVA_HOME).
    assert_eq!(paper.java_versions, "17\n21");
    // Each Fabric job starts the versions it built, with the loader and Fabric API it built against.
    let fabric: Vec<&versionloom::plan::Batch> = with.iter().filter(|b| b.target == "fabric").collect();
    let started: Vec<String> = fabric.iter().flat_map(|b| b.smoke.iter().map(|r| r.minecraft.clone())).collect();
    assert_eq!(started, s(&list));
    assert!(fabric.iter().all(|b| b.smoke.len() == b.items.len()));
    let first = &fabric[0].smoke[0];
    assert_eq!(first.values["fabric_loader"], "0.18.6");
    assert_eq!(first.values["fabric_api"], "0.1+1.20.4");
}

#[test]
fn smoke_can_be_limited_to_targets_and_versions() {
    let only = jobs("[smoke]\neula = true\ntargets = [\"fabric\"]\nwhen = \">=1.20.5\"", &["1.20.4", "1.20.5", "1.21.1"]);
    let paper = only.iter().find(|b| b.target == "paper").unwrap();
    assert!(paper.smoke.is_empty());
    assert_eq!(paper.java_versions, "21");
    let started: Vec<String> = only.iter().flat_map(|b| b.smoke.iter().map(|r| r.minecraft.clone())).collect();
    assert_eq!(started, s(&["1.20.5", "1.21.1"]));
}

#[test]
fn matrix_entries_without_servers_look_as_before() {
    let plain = jobs("", &["1.21.1"]);
    let json = serde_json::to_value(&plain[0]).unwrap();
    assert!(json.get("smoke").is_none());
    let with = jobs(SMOKE, &["1.21.1"]);
    let json = serde_json::to_value(&with[0]).unwrap();
    assert_eq!(json["smoke"][0]["minecraft"], "1.21.1");
    let back: versionloom::plan::Batch = serde_json::from_value(json).unwrap();
    assert_eq!(back, with[0]);
}

#[test]
fn names_come_from_the_jar() {
    let plugin = jar(&[("plugin.yml", b"main: a.B\nname: ConfigStackMC\nversion: '1.0'\n")]);
    assert_eq!(smoke::plugin_name(&plugin).unwrap(), "ConfigStackMC");
    let paper = jar(&[("paper-plugin.yml", b"name: \"Quoted\"\n"), ("plugin.yml", b"name: Other\n")]);
    assert_eq!(smoke::plugin_name(&paper).unwrap(), "Quoted");
    assert!(smoke::plugin_name(&jar(&[("a.txt", b"")])).is_err());
    assert_eq!(smoke::mod_id(&jar(&[("fabric.mod.json", &mod_json("1.21.1"))])).unwrap(), "example");
}

const PAPER_LOG: &str = "\
[12:00:01 INFO]: Starting minecraft server version 1.21.1
[12:00:03 INFO]: [ConfigStackMC] Loading server plugin ConfigStackMC v1.1.0
[12:00:05 INFO]: [ConfigStackMC] Enabling ConfigStackMC v1.1.0
[12:00:09 INFO]: Done (7.912s)! For help, type \"help\"
";

const FABRIC_LOG: &str = "\
[12:00:00] [main/INFO]: Loading Minecraft 1.21.1 with Fabric Loader 0.16.9
[12:00:00] [main/INFO]: Loading 4 mods:
\t- configstackmc 1.1.0
\t- fabricloader 0.16.9
\t- java 21
\t- minecraft 1.21.1
[12:00:06] [Server thread/INFO]: Done (4,501s)! For help, type \"help\"
";

#[test]
fn logs_are_judged() {
    assert_eq!(smoke::loaded("paper", PAPER_LOG, "ConfigStackMC"), None);
    assert_eq!(smoke::loaded("paper", PAPER_LOG, "Other").unwrap(), "Paper never enabled Other");
    let broken = PAPER_LOG.replace(
        "[12:00:05 INFO]: [ConfigStackMC] Enabling ConfigStackMC v1.1.0",
        "[12:00:05 INFO]: [ConfigStackMC] Enabling ConfigStackMC v1.1.0\n[12:00:05 ERROR]: Error occurred while enabling ConfigStackMC v1.1.0 (Is it up to date?)",
    );
    assert!(smoke::loaded("paper", &broken, "ConfigStackMC").unwrap().contains("Error occurred while enabling"));
    let unstarted = PAPER_LOG.lines().take(3).collect::<Vec<_>>().join("\n");
    assert_eq!(smoke::loaded("paper", &unstarted, "ConfigStackMC").unwrap(), "the server stopped before it finished starting");

    assert_eq!(smoke::loaded("fabric", FABRIC_LOG, "configstackmc"), None);
    assert_eq!(smoke::loaded("fabric", FABRIC_LOG, "config").unwrap(), "Fabric Loader did not list the mod config");
    let incompatible = "[main/ERROR]: Incompatible mods found!\n - Mod 'X' (configstackmc) requires minecraft 1.21.2\n";
    let reason = smoke::loaded("fabric", incompatible, "configstackmc").unwrap();
    assert!(reason.starts_with("Fabric Loader reported: Incompatible mods found!"));
    assert!(reason.ends_with("(Mod 'X' (configstackmc) requires minecraft 1.21.2)"), "{reason}");
}

#[test]
fn failed_log_excerpt_starts_at_the_problem() {
    let mut log: String = (0..100).map(|i| format!("line {i}\n")).collect();
    assert_eq!(smoke::excerpt(&log).first().unwrap(), "line 70");
    log.push_str("[main/ERROR]: Mod resolution failed\n\t - Mod 'X' (configstackmc) requires fabric-api\n");
    log.push_str("more\n");
    let part = smoke::excerpt(&log);
    assert_eq!(part.len(), 3);
    assert!(part[0].contains("Mod resolution failed"));
}

#[test]
fn java_comes_from_setup_java() {
    let env = |k: &str| match k {
        "JAVA_HOME_17_X64" => Some("/opt/jdk17".to_string()),
        "JAVA_HOME_21_ARM64" => Some("/opt/jdk21".to_string()),
        _ => None,
    };
    assert_eq!(smoke::java_program(17, &env), PathBuf::from("/opt/jdk17/bin/java"));
    assert_eq!(smoke::java_program(21, &env), PathBuf::from("/opt/jdk21/bin/java"));
    assert_eq!(smoke::java_program(8, &env), PathBuf::from("java"));
}

fn outcome(mc: &str, passed: bool) -> Outcome {
    Outcome {
        target: "t".into(),
        minecraft: mc.into(),
        java: 21,
        passed,
        reason: (!passed).then(|| "Paper never enabled X".into()),
        setup_seconds: 3,
        run_seconds: 20,
    }
}

fn built(mc: Option<&str>) -> BuildResult {
    BuildResult {
        target: "t".into(),
        minecraft: mc.map(String::from),
        status: "built".into(),
        fingerprint: Some("f".into()),
        jar: Some("t.jar".into()),
        values: Default::default(),
        reason: None,
        seconds: 1,
    }
}

#[test]
fn a_failed_test_holds_the_jar_back() {
    let mut per_version = vec![built(Some("1.21")), built(Some("1.21.1"))];
    let changed = smoke::apply(&mut per_version, &[outcome("1.21", true), outcome("1.21.1", false)]);
    assert_eq!(changed, vec![1]);
    assert_eq!(per_version[0].status, "built");
    assert_eq!(per_version[1].status, "failed");
    assert_eq!(per_version[1].reason.as_deref(), Some("the jar built, but the server test failed: Paper never enabled X"));

    let mut once = vec![built(None)];
    smoke::apply(&mut once, &[outcome("1.20.4", false), outcome("1.21", true), outcome("1.21.1", false)]);
    assert_eq!(once[0].reason.as_deref(), Some("the jar built, but the server test failed on 1.20.4 and 1.21.1: Paper never enabled X"));

    let lines = smoke::summary_lines("t", &[outcome("1.21", true), outcome("1.21.1", false)]);
    assert_eq!(lines[2], "| 1.21 | 21 | loaded | 3 s | 20 s |  |");
    assert_eq!(lines.last().unwrap(), "2 server test(s), 46 s of server time, 23 s on average");
}

// ---- starting a server: a shell script stands in for java and prints what Paper would

fn stand_in(dir: &Path, script: &str) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join("java");
    std::fs::write(&path, format!("#!/bin/bash\n{script}")).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn workdir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("vl-servers-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("server")).unwrap();
    std::fs::write(dir.join("plugin.jar"), b"jar").unwrap();
    dir
}

fn quick() -> Smoke {
    Smoke { targets: vec![], when: String::new(), timeout: 30, parallel: 1, memory: "1G".into(), block: true }
}

fn prepared(dir: &Path) -> Prepared {
    Prepared { dir: dir.join("server"), args: vec!["-jar".into(), "paper.jar".into(), "--nogui".into()], drop_in: "plugins", extra: vec![] }
}

const PAPER_LIKE: &str = r#"
test -f eula.txt && grep -q server-port=30065 server.properties && test -f plugins/plugin.jar || { echo "not set up"; exit 3; }
echo "[INFO]: [Fixture] Enabling Fixture v1.0"
echo "[INFO]: Done (1.234s)! For help, type \"help\""
read -r command
echo "[INFO]: got $command"
[ "$command" = stop ] && echo "[INFO]: Stopping server" && exit 0
exit 4
"#;

#[test]
fn a_server_is_started_checked_and_stopped() {
    let dir = workdir("ok");
    let java = stand_in(&dir.join("bin"), PAPER_LIKE);
    let (problem, seconds, log, _) = smoke::start("paper", &prepared(&dir), &dir.join("plugin.jar"), "Fixture", &java, &quick(), 30065).unwrap();
    assert_eq!(problem, None, "{log}");
    assert!(log.contains("got stop"), "{log}");
    assert!(seconds < 10);
    // The plugin and the world are gone again; the downloaded server would stay.
    assert!(!dir.join("server/plugins").exists());
}

#[test]
fn a_plugin_that_does_not_load_fails() {
    let dir = workdir("missing");
    let java = stand_in(&dir.join("bin"), PAPER_LIKE);
    let (problem, _, _, held) = smoke::start("paper", &prepared(&dir), &dir.join("plugin.jar"), "Other", &java, &quick(), 30065).unwrap();
    assert_eq!(problem.unwrap(), "Paper never enabled Other");
    // What the plugins folder held is read before the test folder is cleaned up.
    assert_eq!(held.len(), 1, "{held:?}");
    assert!(held[0].starts_with("plugin.jar: "), "{held:?}");
}

#[test]
fn a_server_that_hangs_is_stopped_at_the_timeout() {
    let dir = workdir("hang");
    let java = stand_in(&dir.join("bin"), "echo starting\nsleep 120\n");
    let mut smoke = quick();
    smoke.timeout = 1;
    let began = std::time::Instant::now();
    let (problem, _, _, _) = smoke::start("paper", &prepared(&dir), &dir.join("plugin.jar"), "Fixture", &java, &smoke, 30065).unwrap();
    assert_eq!(problem.unwrap(), "the server did not finish starting within 1 s");
    assert!(began.elapsed().as_secs() < 20);
}

#[test]
fn a_server_that_crashes_fails() {
    let dir = workdir("crash");
    let java = stand_in(&dir.join("bin"), "echo '[INFO]: [Fixture] Enabling Fixture v1.0'\necho 'Exception in thread main' >&2\nexit 1\n");
    let (problem, _, log, _) = smoke::start("paper", &prepared(&dir), &dir.join("plugin.jar"), "Fixture", &java, &quick(), 30065).unwrap();
    assert_eq!(problem.unwrap(), "the server stopped before it finished starting");
    assert!(log.contains("Exception in thread main"));
}

#[test]
fn fabric_api_modules_come_from_the_pom() {
    let pom = r#"<project>
  <dependencies>
    <dependency>
      <groupId>net.fabricmc.fabric-api</groupId>
      <artifactId>fabric-lifecycle-events-v1</artifactId>
      <version>2.0.11+54e4b2a160</version>
      <scope>compile</scope>
    </dependency>
    <dependency>
      <groupId>net.fabricmc.fabric-api</groupId>
      <artifactId>fabric-api-base</artifactId>
      <version>0.4.9+e62f51a360</version>
    </dependency>
    <dependency>
      <groupId>net.fabricmc</groupId>
      <artifactId>fabric-loader</artifactId>
      <version>0.14.8</version>
    </dependency>
    <dependency>
      <groupId>net.fabricmc.fabric-api</groupId>
      <artifactId>fabric-gametest-api-v1</artifactId>
      <version>1.0.0</version>
      <scope>test</scope>
    </dependency>
    <dependency>
      <groupId>net.fabricmc.fabric-api</groupId>
      <artifactId>../evil</artifactId>
      <version>1</version>
    </dependency>
  </dependencies>
</project>"#;
    assert_eq!(
        smoke::fabric_api_modules(pom),
        vec![
            ("fabric-lifecycle-events-v1".to_string(), "2.0.11+54e4b2a160".to_string()),
            ("fabric-api-base".to_string(), "0.4.9+e62f51a360".to_string()),
        ]
    );
}
