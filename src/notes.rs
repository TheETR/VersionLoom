// VersionLoom by TheETR (https://github.com/TheETR/VersionLoom). MIT License, see LICENSE.

//! Release titles and notes, and the one-time label for releases made before VersionLoom.

use crate::config::{render, Config, Values};
use crate::model::{embed, ReleaseInfo};
use crate::{versions, Result};

pub const LEGACY_START: &str = "<!-- versionloom-legacy:start -->";
pub const LEGACY_END: &str = "<!-- versionloom-legacy:end -->";
pub const LEGACY_PREFIX: &str = "[Legacy] ";

fn base_values(config: &Config, info: &ReleaseInfo, current: &str) -> Values {
    let ordered = versions::sort(&info.minecraft_versions);
    let mut v = Values::new();
    let mut put = |k: &str, x: String| {
        v.insert(k.into(), x);
    };
    put("name", config.name.clone());
    put("version", info.plugin_version.clone());
    put("current_version", current.into());
    put("span", versions::span(&ordered));
    put("range", versions::range_label(&ordered));
    put("first", ordered.first().cloned().unwrap_or_default());
    put("last", ordered.last().cloned().unwrap_or_default());
    put("list", versions::human_list(&ordered));
    put("latest", if info.plugin_version == current { config.latest_label.clone() } else { String::new() });
    put("tag", info.tag.clone());
    v
}

pub fn title(config: &Config, info: &ReleaseInfo, current: &str) -> Result<String> {
    render(&config.title, &base_values(config, info, current), "release.title")
}

pub fn body(config: &Config, info: &ReleaseInfo, repository: &str, current: &str) -> Result<String> {
    let mut info = info.clone();
    for t in config.ids() {
        info.state_mut(&t);
    }
    let ordered = versions::sort(&info.minecraft_versions);
    let base = format!("https://github.com/{repository}/releases/download/{}", info.tag);
    let page = format!("https://github.com/{repository}/releases");
    let values = base_values(config, &info, current);
    let name = &config.name;
    let mut lines: Vec<String> = Vec::new();

    if info.plugin_version == current {
        lines.push(format!(
            "**{name} v{} for Minecraft {}.** This is the newest version of {name}.",
            info.plugin_version, values["list"]
        ));
    } else {
        lines.push(format!(
            "**{name} v{} for Minecraft {}.** A newer version, v{current}, is out: look for \"{name} v{current}\" \
             and your Minecraft version on the [releases page]({page}).",
            info.plugin_version, values["list"]
        ));
    }
    lines.push(String::new());
    lines.push(format!("Minecraft: {}", ordered.iter().map(|v| format!("`{v}`")).collect::<Vec<_>>().join(" ")));
    lines.push(format!(
        "Families: {}",
        versions::families(&ordered).iter().map(|v| format!("`{v}`")).collect::<Vec<_>>().join(" ")
    ));
    let loaders = info.loaders();
    if !loaders.is_empty() {
        lines.push(format!("Loaders: {}", loaders.iter().map(|l| format!("`{l}`")).collect::<Vec<_>>().join(" ")));
    }
    lines.push(String::new());

    let mut rows = Vec::new();
    for target in &config.targets {
        let state = info.state(&target.id);
        if let (true, Some(asset)) = (state.status == "built", state.asset.as_ref()) {
            let place = if target.install_to.is_empty() { String::new() } else { format!("`{}`", target.install_to) };
            rows.push(format!("| {} | [{asset}]({base}/{asset}) | {place} |", target.label));
        }
    }
    if !rows.is_empty() {
        lines.push("| Use it on | Download | Put it in |".into());
        lines.push("|:--|:--|:--|".into());
        lines.extend(rows);
        lines.push(String::new());
    }

    for target in &config.targets {
        let state = info.state(&target.id);
        let mut text_values = values.clone();
        text_values.extend(state.values.clone());
        text_values.insert("target".into(), target.id.clone());
        text_values.insert("label".into(), target.label.clone());
        text_values.insert("minimum".into(), if target.minimum.is_empty() { ordered[0].clone() } else { target.minimum.clone() });
        text_values.insert("reason".into(), state.reason.clone().unwrap_or_default());
        let template = if state.status == "built" {
            target.requirements.clone()
        } else if state.status == "failed" {
            if target.failed.is_empty() { "There is no {{label}} jar for this version: its build failed.".into() } else { target.failed.clone() }
        } else if target.supports(&ordered[0]) || target.supports(ordered.last().unwrap()) {
            if !target.missing.is_empty() {
                target.missing.clone()
            } else if state.reason.as_deref().is_some_and(|r| !r.is_empty()) {
                "There is no {{label}} jar yet ({{reason}}). It is added to this release automatically once it can be built.".into()
            } else {
                "There is no {{label}} jar yet. It is added to this release automatically once it can be built.".into()
            }
        } else if !target.minimum.is_empty() {
            format!("There is no {{{{label}}}} jar here: it starts at Minecraft {}.", target.minimum)
        } else {
            String::new()
        };
        if !template.is_empty() {
            lines.push(render(&template, &text_values, &format!("target {} text", target.id))?);
        }
    }

    for note in &config.notes {
        if versions::matches(&ordered[0], &note.when) || versions::matches(ordered.last().unwrap(), &note.when) {
            lines.push(String::new());
            lines.push(render(note.text.trim_end(), &values, "note")?);
        }
    }

    if ordered.len() > 1 {
        lines.push(String::new());
        lines.push(
            "These Minecraft versions share one release because the files built for them are exactly the same code, \
             so the same files work on each."
                .into(),
        );
    }
    lines.push(String::new());
    lines.push(format!("Another Minecraft version? Each one has its own release on the [releases page]({page})."));
    lines.push(String::new());
    lines.push(format!("Checksums: [SHA256SUMS.txt]({base}/SHA256SUMS.txt). Released with VersionLoom."));
    Ok(embed(&lines.join("\n"), &info))
}

/// The release of the current plugin version for the newest Minecraft version.
pub fn newest<'a>(releases: &'a [ReleaseInfo], current: &str) -> Option<&'a ReleaseInfo> {
    let mut best: Option<&ReleaseInfo> = None;
    for r in releases.iter().filter(|r| r.plugin_version == current && !r.minecraft_versions.is_empty()) {
        let k = versions::key(r.minecraft_versions.last().unwrap());
        if best.is_none_or(|b| k > versions::key(b.minecraft_versions.last().unwrap())) {
            best = Some(r);
        }
    }
    best
}

/// Title and notes for a release made before VersionLoom.
///
/// The title gets "[Legacy] " in front; the notes get a short block on top that points to the new
/// release for each Minecraft version the old release names. Tags, files and the rest of the notes
/// stay exactly as they were. Running it on its own output gives the same result.
pub fn legacy(
    config: &Config,
    title_text: &str,
    body_text: Option<&str>,
    mentioned: &[String],
    releases: &[ReleaseInfo],
    repository: &str,
    current: &str,
) -> Result<(String, String)> {
    let new_title =
        if title_text.starts_with(LEGACY_PREFIX) { title_text.to_string() } else { format!("{LEGACY_PREFIX}{title_text}") };
    let mut rest = body_text.unwrap_or("").replace("\r\n", "\n");
    if let (Some(s), Some(_)) = (rest.find(LEGACY_START), rest.find(LEGACY_END)) {
        let before = rest[..s].to_string();
        let after_start = &rest[s + LEGACY_START.len()..];
        let after = match after_start.find(LEGACY_END) {
            Some(e) => after_start[e + LEGACY_END.len()..].to_string(),
            None => String::new(),
        };
        rest = format!("{before}{after}").trim_start_matches('\n').to_string();
    }
    let page = format!("https://github.com/{repository}/releases");
    let current_releases: Vec<&ReleaseInfo> = releases.iter().filter(|r| r.plugin_version == current).collect();
    let mut block = vec![
        LEGACY_START.to_string(),
        "> [!WARNING]".to_string(),
        format!(
            "> **Legacy release** from before {} had one release per Minecraft version. It stays here for anyone who already uses it.",
            config.name
        ),
    ];
    let pointers: Vec<(String, &ReleaseInfo)> = versions::sort(mentioned)
        .into_iter()
        .filter_map(|mc| current_releases.iter().find(|r| r.minecraft_versions.contains(&mc)).map(|r| (mc, *r)))
        .collect();
    if !pointers.is_empty() {
        block.push(">".into());
        block.push("> The current release for each Minecraft version named here:".into());
        let mut seen: Vec<&str> = Vec::new();
        for (_, release) in &pointers {
            if seen.contains(&release.tag.as_str()) {
                continue;
            }
            seen.push(&release.tag);
            let covered: Vec<&String> = pointers.iter().filter(|(_, r)| r.tag == release.tag).map(|(m, _)| m).collect();
            block.push(format!(
                "> - Minecraft {}: [{}]({page}/tag/{})",
                versions::human_list(&covered),
                title(config, release, current)?,
                release.tag
            ));
        }
    } else if let Some(top) = newest(releases, current) {
        block.push(format!("> Newest: [{}]({page}/tag/{})", title(config, top, current)?, top.tag));
    }
    block.push(format!("> Every Minecraft version has its own release on the [releases page]({page})."));
    block.push(LEGACY_END.into());
    Ok((new_title, format!("{}\n\n{rest}", block.join("\n"))))
}
