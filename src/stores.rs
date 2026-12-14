// VersionLoom by TheETR (https://github.com/TheETR/VersionLoom). MIT License, see LICENSE.

//! `versionloom stores`: check the Modrinth, CurseForge and Hangar tokens before the first upload.
//!
//! Only reads: it asks each store who the token belongs to and whether the configured project is
//! there. Nothing is uploaded or changed.

use serde_json::Value;

use crate::config::Store;
use crate::upload::{token_name, Http};
use crate::Result;

/// How one store's check went.
#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub store: String,
    pub ok: bool,
    pub lines: Vec<String>,
}

fn base(var: &str, default: &str) -> String {
    std::env::var(var).ok().filter(|s| !s.is_empty()).unwrap_or_else(|| default.into()).trim_end_matches('/').to_string()
}

fn json(raw: &[u8]) -> Value {
    serde_json::from_slice(raw).unwrap_or(Value::Null)
}

fn refused(e: &crate::Error) -> bool {
    matches!(e.status(), Some(401) | Some(403))
}

/// Modrinth: who the token is, and whether they are on the project's team.
pub fn modrinth(http: &mut dyn Http, token: &str, project: Option<&str>) -> Check {
    let api = base("MODRINTH_API_URL", "https://api.modrinth.com/v2");
    let headers = vec![("Authorization".to_string(), token.to_string()), ("Accept".to_string(), "application/json".to_string())];
    let mut check = Check { store: "modrinth".into(), ok: false, lines: vec![] };
    let user = match http.send("GET", &format!("{api}/user"), &headers, None) {
        Ok(raw) => json(&raw),
        Err(e) if refused(&e) => {
            check.lines.push("Modrinth turned the token down. Make a new personal access token with the scopes Read user data, Read projects, Create versions and Write versions.".into());
            return check;
        }
        Err(e) => {
            check.lines.push(format!("Modrinth could not be asked: {e}"));
            return check;
        }
    };
    let name = user["username"].as_str().unwrap_or("?").to_string();
    let user_id = user["id"].as_str().unwrap_or_default().to_string();
    check.lines.push(format!("the token belongs to {name}"));
    let Some(project) = project else {
        check.ok = true;
        return check;
    };
    let found = match http.send("GET", &format!("{api}/project/{project}"), &headers, None) {
        Ok(raw) => json(&raw),
        Err(e) if e.status() == Some(404) => {
            check.lines.push(format!("Modrinth has no project \"{project}\" that this token can see; check upload.modrinth.project"));
            return check;
        }
        Err(e) => {
            check.lines.push(format!("the project could not be read: {e}"));
            return check;
        }
    };
    let title = found["title"].as_str().unwrap_or(project).to_string();
    let team = found["team"].as_str().unwrap_or_default();
    let members = http.send("GET", &format!("{api}/team/{team}/members"), &headers, None).map(|r| json(&r)).unwrap_or(Value::Null);
    let member = members.as_array().into_iter().flatten().find(|m| m["user"]["id"].as_str() == Some(user_id.as_str()));
    match member {
        Some(m) => {
            // Modrinth's permission bits: 1 = upload versions.
            let upload = m["permissions"].as_u64().is_none_or(|p| p & 1 == 1);
            if upload {
                check.lines.push(format!("{name} may upload to \"{title}\" ({})", found["project_type"].as_str().unwrap_or("project")));
                check.ok = true;
            } else {
                check.lines.push(format!("{name} is on the team of \"{title}\" but may not upload versions"));
            }
        }
        None => check.lines.push(format!("{name} is not on the team of \"{title}\", so uploads would be refused")),
    }
    check
}

/// CurseForge: the upload API accepts the token. It cannot say who owns it or which projects it may
/// upload to, so that part shows only at the first upload.
pub fn curseforge(http: &mut dyn Http, token: &str, project: Option<&str>) -> Check {
    let api = base("CURSEFORGE_API_URL", "https://minecraft.curseforge.com");
    let headers = vec![("X-Api-Token".to_string(), token.to_string()), ("Accept".to_string(), "application/json".to_string())];
    let mut check = Check { store: "curseforge".into(), ok: false, lines: vec![] };
    match http.send("GET", &format!("{api}/api/game/versions"), &headers, None) {
        Ok(raw) => {
            let count = json(&raw).as_array().map(|a| a.len()).unwrap_or(0);
            check.lines.push(format!("the upload API accepts the token ({count} game versions listed)"));
            if let Some(p) = project {
                check.lines.push(format!("project {p}: CurseForge only says whether the token may upload there at the first upload"));
            }
            check.ok = true;
        }
        Err(e) if refused(&e) => check.lines.push("CurseForge turned the token down. Make a new one under Account → API tokens on curseforge.com.".into()),
        Err(e) => check.lines.push(format!("CurseForge could not be asked: {e}")),
    }
    check
}

/// Hangar: the API key can sign in, and the project exists.
pub fn hangar(http: &mut dyn Http, token: &str, project: Option<&str>) -> Check {
    let api = base("HANGAR_API_URL", "https://hangar.papermc.io/api/v1");
    let mut check = Check { store: "hangar".into(), ok: false, lines: vec![] };
    let accept = vec![("Accept".to_string(), "application/json".to_string())];
    let jwt = match http.send("POST", &format!("{api}/authenticate?apiKey={token}"), &accept, None) {
        Ok(raw) => json(&raw)["token"].as_str().unwrap_or_default().to_string(),
        Err(e) if refused(&e) => {
            check.lines.push("Hangar turned the API key down. Make a new one under your Hangar settings → API keys, with the create_version permission.".into());
            return check;
        }
        Err(e) => {
            check.lines.push(format!("Hangar could not be asked: {e}"));
            return check;
        }
    };
    check.lines.push("the API key signs in".into());
    let Some(project) = project else {
        check.ok = true;
        return check;
    };
    let headers = vec![("Authorization".to_string(), jwt), ("Accept".to_string(), "application/json".to_string())];
    match http.send("GET", &format!("{api}/projects/{project}"), &headers, None) {
        Ok(raw) => {
            let found = json(&raw);
            check.lines.push(format!("project \"{}\" by {} is there", found["name"].as_str().unwrap_or(project), found["namespace"]["owner"].as_str().unwrap_or("?")));
            check.ok = true;
        }
        Err(e) if e.status() == Some(404) => check.lines.push(format!("Hangar has no project \"{project}\"; check upload.hangar.project")),
        Err(e) => check.lines.push(format!("the project could not be read: {e}")),
    }
    check
}

/// Check every store: the configured ones, or, without [upload], each one whose token is set.
pub fn run(stores: &[Store], token: &dyn Fn(&str) -> Option<String>, http: &mut dyn Http) -> Result<Vec<Check>> {
    let mut wanted: Vec<(String, Option<String>)> = stores.iter().map(|s| (s.platform.clone(), Some(s.project.clone()))).collect();
    if wanted.is_empty() {
        wanted = ["modrinth", "curseforge", "hangar"].iter().filter(|p| token(p).is_some()).map(|p| (p.to_string(), None)).collect();
    }
    let mut out = Vec::new();
    for (platform, project) in wanted {
        let Some(key) = token(&platform) else {
            out.push(Check { store: platform.clone(), ok: false, lines: vec![format!("no {} is set, so nothing is sent there", token_name(&platform))] });
            continue;
        };
        let check = match platform.as_str() {
            "modrinth" => modrinth(http, &key, project.as_deref()),
            "curseforge" => curseforge(http, &key, project.as_deref()),
            _ => hangar(http, &key, project.as_deref()),
        };
        out.push(check);
    }
    Ok(out)
}
