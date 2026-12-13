// VersionLoom by TheETR (https://github.com/TheETR/VersionLoom). MIT License, see LICENSE.

//! Looking inside jars: a fingerprint of the code, and rewriting Fabric's metadata for a shared release.

use std::io::{Cursor, Read, Write};

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::config::fnmatch;
use crate::{fail, versions, Result};

pub fn sha256(data: &[u8]) -> String {
    hex(&Sha256::digest(data))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Hash of everything inside a jar except the files that only name a version.
///
/// Two jars with the same fingerprint contain the same bytecode and resources. Fabric jars refer to
/// Minecraft through intermediary names (or, from 26.1, Mojang's own names), which stay the same from
/// one hotfix to the next, so a jar built for one version finds everything it needs on the other.
/// Nested jars (Fabric's jar-in-jar) are fingerprinted the same way.
pub fn fingerprint(data: &[u8], ignore: &[String]) -> Result<String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(data))?;
    let mut names: Vec<String> = archive.file_names().map(String::from).collect();
    names.sort();
    names.dedup();
    let mut digest = Sha256::new();
    for name in names {
        if name.ends_with('/') || ignore.iter().any(|p| fnmatch(&name, p)) {
            continue;
        }
        let mut content = Vec::new();
        archive.by_name(&name)?.read_to_end(&mut content)?;
        if name.ends_with(".jar") {
            content = fingerprint(&content, ignore)?.into_bytes();
        }
        digest.update(name.as_bytes());
        digest.update([0u8]);
        digest.update(Sha256::digest(&content));
    }
    Ok(hex(&digest.finalize()))
}

/// Rewrite fabric.mod.json so Fabric Loader accepts the jar on every version of its release.
///
/// depends.minecraft becomes the exact list of versions. If the description names the single version
/// the jar was built for, that mention becomes the whole list. Everything else stays as built.
pub fn patch_fabric_mod_json(data: &[u8], minecraft_versions: &[String]) -> Result<Vec<u8>> {
    let ordered = versions::sort(minecraft_versions);
    if ordered.is_empty() {
        return Err(fail!("no Minecraft versions to write into fabric.mod.json"));
    }
    let mut source = zip::ZipArchive::new(Cursor::new(data))?;
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..source.len() {
        let file = source.by_index(i)?;
        if file.name() != "fabric.mod.json" {
            writer.raw_copy_file(file)?;
            continue;
        }
        let mut file = file;
        let mut raw = Vec::new();
        file.read_to_end(&mut raw)?;
        drop(file);
        let mut meta: Value = serde_json::from_slice(&raw)?;
        let object = meta.as_object_mut().ok_or_else(|| fail!("fabric.mod.json is not a JSON object"))?;
        let depends = object.entry("depends").or_insert_with(|| Value::Object(Default::default()));
        let depends = depends.as_object_mut().ok_or_else(|| fail!("fabric.mod.json depends is not an object"))?;
        let built_for = depends.get("minecraft").and_then(|v| v.as_str()).map(String::from);
        let list = if ordered.len() == 1 { Value::String(ordered[0].clone()) } else { serde_json::json!(ordered) };
        depends.insert("minecraft".into(), list);
        if let (Some(built), Some(Value::String(description))) = (built_for, object.get_mut("description")) {
            if description.contains(&built) {
                *description = description.replace(&built, &versions::human_list(&ordered));
            }
        }
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        writer.start_file("fabric.mod.json", options)?;
        writer.write_all((serde_json::to_string_pretty(&meta)? + "\n").as_bytes())?;
    }
    Ok(writer.finish()?.into_inner())
}

/// Rewrite the jar's version file for a shared release, by the target's `patch` setting.
pub fn patch(kind: &str, data: &[u8], minecraft_versions: &[String]) -> Result<Vec<u8>> {
    match kind {
        "" => Ok(data.to_vec()),
        "fabric.mod.json" => patch_fabric_mod_json(data, minecraft_versions),
        "mods.toml" => patch_mods_toml(data, minecraft_versions),
        other => Err(fail!("unknown patch {other}")),
    }
}

/// Rewrite META-INF/neoforge.mods.toml and META-INF/mods.toml so NeoForge and Forge accept the jar
/// on every version of its release.
///
/// The versionRange of the dependency on "minecraft" becomes exactly those versions, written as a
/// Maven range set: [1.21] for one version, [1.21],[1.21.1] for two. Only that line changes; the
/// rest of the file, comments and layout included, stays as built.
pub fn patch_mods_toml(data: &[u8], minecraft_versions: &[String]) -> Result<Vec<u8>> {
    let ordered = versions::sort(minecraft_versions);
    if ordered.is_empty() {
        return Err(fail!("no Minecraft versions to write into mods.toml"));
    }
    let range = ordered.iter().map(|v| format!("[{v}]")).collect::<Vec<_>>().join(",");
    let mut source = zip::ZipArchive::new(Cursor::new(data))?;
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..source.len() {
        let file = source.by_index(i)?;
        let name = file.name().to_string();
        if !crate::config::MODS_TOML.contains(&name.as_str()) {
            writer.raw_copy_file(file)?;
            continue;
        }
        let mut file = file;
        let mut raw = String::new();
        file.read_to_string(&mut raw).map_err(|e| fail!("{name}: {e}"))?;
        drop(file);
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        writer.start_file(name, options)?;
        writer.write_all(set_minecraft_range(&raw, &range).as_bytes())?;
    }
    Ok(writer.finish()?.into_inner())
}

/// Set versionRange in every [[dependencies.*]] table whose modId is "minecraft".
pub fn set_minecraft_range(text: &str, range: &str) -> String {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mut out = String::with_capacity(text.len() + 64);
    let mut i = 0;
    while i < lines.len() {
        let header = lines[i].trim_start();
        if !header.starts_with("[[dependencies.") {
            out.push_str(lines[i]);
            i += 1;
            continue;
        }
        // The table runs until the next header.
        let mut end = i + 1;
        while end < lines.len() && !lines[end].trim_start().starts_with('[') {
            end += 1;
        }
        let block = &lines[i..end];
        let is_minecraft = block.iter().any(|l| key_value(l).is_some_and(|(k, v)| k == "modId" && v == "minecraft"));
        if !is_minecraft {
            block.iter().for_each(|l| out.push_str(l));
            i = end;
            continue;
        }
        let has_range = block.iter().any(|l| key_value(l).is_some_and(|(k, _)| k == "versionRange"));
        for line in block {
            let key = key_value(line).map(|(k, _)| k);
            let indent = &line[..line.len() - line.trim_start().len()];
            if key == Some("versionRange") {
                let newline = if line.ends_with("\r\n") { "\r\n" } else if line.ends_with('\n') { "\n" } else { "" };
                out.push_str(&format!("{indent}versionRange = \"{range}\"{newline}"));
                continue;
            }
            out.push_str(line);
            if key == Some("modId") && !has_range {
                if !line.ends_with('\n') {
                    out.push('\n');
                }
                out.push_str(&format!("{indent}versionRange = \"{range}\"\n"));
            }
        }
        i = end;
    }
    out
}

/// key = "value" on one line, quotes and a trailing comment dropped.
fn key_value(line: &str) -> Option<(&str, &str)> {
    let (key, rest) = line.split_once('=')?;
    let key = key.trim();
    let rest = rest.trim();
    let quote = rest.chars().next().filter(|c| *c == '"' || *c == '\'')?;
    let inner = &rest[1..];
    let value = &inner[..inner.find(quote)?];
    Some((key, value))
}

/// A jar in memory, for tests.
pub fn make_jar(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in files {
        writer.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        writer.write_all(content).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

pub fn read_entry(data: &[u8], name: &str) -> Result<Vec<u8>> {
    let mut archive = zip::ZipArchive::new(Cursor::new(data))?;
    let mut out = Vec::new();
    archive.by_name(name)?.read_to_end(&mut out)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mod_json(mc: &str) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({"id": "example", "description": format!("Example for Minecraft {mc}."),
            "depends": {"minecraft": mc, "fabric-lifecycle-events-v1": "*"}})).unwrap()
    }

    fn ignore() -> Vec<String> {
        vec!["META-INF/MANIFEST.MF".into(), "fabric.mod.json".into()]
    }

    #[test]
    fn fingerprint_ignores_version_metadata_only() {
        let a = make_jar(&[("A.class", b"code"), ("fabric.mod.json", &mod_json("1.21")), ("META-INF/MANIFEST.MF", b"x")]);
        let b = make_jar(&[("A.class", b"code"), ("fabric.mod.json", &mod_json("1.21.1")), ("META-INF/MANIFEST.MF", b"y")]);
        let c = make_jar(&[("A.class", b"other"), ("fabric.mod.json", &mod_json("1.21"))]);
        assert_eq!(fingerprint(&a, &ignore()).unwrap(), fingerprint(&b, &ignore()).unwrap());
        assert_ne!(fingerprint(&a, &ignore()).unwrap(), fingerprint(&c, &ignore()).unwrap());
        let nested_a = make_jar(&[("META-INF/jars/x.jar", &a)]);
        let nested_c = make_jar(&[("META-INF/jars/x.jar", &c)]);
        assert_ne!(fingerprint(&nested_a, &ignore()).unwrap(), fingerprint(&nested_c, &ignore()).unwrap());
    }

    #[test]
    fn patch_lists_every_version() {
        let jar = make_jar(&[("A.class", b"code"), ("fabric.mod.json", &mod_json("1.21"))]);
        let list: Vec<String> = vec!["1.21.1".into(), "1.21".into()];
        let patched = patch_fabric_mod_json(&jar, &list).unwrap();
        let meta: Value = serde_json::from_slice(&read_entry(&patched, "fabric.mod.json").unwrap()).unwrap();
        assert_eq!(meta["depends"]["minecraft"], serde_json::json!(["1.21", "1.21.1"]));
        assert_eq!(meta["description"], "Example for Minecraft 1.21 and 1.21.1.");
        assert_eq!(meta["depends"]["fabric-lifecycle-events-v1"], "*");
        assert_eq!(read_entry(&patched, "A.class").unwrap(), b"code");
        // id stays first: the file keeps its order
        assert!(String::from_utf8(read_entry(&patched, "fabric.mod.json").unwrap()).unwrap().trim_start().starts_with("{\n  \"id\""));
    }

    #[test]
    fn patch_single_version_stays_a_string() {
        let jar = make_jar(&[("fabric.mod.json", &mod_json("1.21"))]);
        let patched = patch_fabric_mod_json(&jar, &["1.21".to_string()]).unwrap();
        let meta: Value = serde_json::from_slice(&read_entry(&patched, "fabric.mod.json").unwrap()).unwrap();
        assert_eq!(meta["depends"]["minecraft"], "1.21");
        assert_eq!(meta["description"], "Example for Minecraft 1.21.");
    }
    const NEO: &str = "modLoader=\"javafml\"\nloaderVersion=\"[4,)\"\n[[mods]]\nmodId=\"example\"\n\n[[dependencies.example]]\n    modId=\"neoforge\"\n    type=\"required\"\n    versionRange=\"[21.1.0,)\"\n\n[[dependencies.example]] # the game\n    modId=\"minecraft\"\n    type=\"required\"\n    versionRange=\"[1.21.1,1.22)\" # built for\n    ordering=\"NONE\"\n";

    #[test]
    fn mods_toml_gets_exact_versions() {
        let jar = make_jar(&[("A.class", b"code"), ("META-INF/neoforge.mods.toml", NEO.as_bytes())]);
        let patched = patch("mods.toml", &jar, &["1.21.1".to_string(), "1.21".to_string()]).unwrap();
        let text = String::from_utf8(read_entry(&patched, "META-INF/neoforge.mods.toml").unwrap()).unwrap();
        assert_eq!(text, NEO.replace("    versionRange=\"[1.21.1,1.22)\" # built for\n", "    versionRange = \"[1.21],[1.21.1]\"\n"));
        assert!(text.contains("versionRange=\"[21.1.0,)\""));
        assert_eq!(read_entry(&patched, "A.class").unwrap(), b"code");
    }

    #[test]
    fn mods_toml_without_range_gets_one() {
        let forge = "[[dependencies.example]]\nmodId='minecraft'\nmandatory=true\n[[dependencies.example]]\nmodId='forge'\n";
        assert_eq!(
            set_minecraft_range(forge, "[1.20.1]"),
            "[[dependencies.example]]\nmodId='minecraft'\nversionRange = \"[1.20.1]\"\nmandatory=true\n[[dependencies.example]]\nmodId='forge'\n"
        );
        assert_eq!(patch("", b"same", &[]).unwrap(), b"same");
    }
}
