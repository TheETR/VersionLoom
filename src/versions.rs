// VersionLoom by TheETR (https://github.com/TheETR/VersionLoom). MIT License, see LICENSE.

//! Minecraft version numbers: parsing, ordering, ranges and conditions.
//!
//! Minecraft release versions are plain dotted numbers: 1.13, 1.21.11, and since 2026 year-based ones
//! like 26.1 and 26.1.2. Snapshots, pre-releases and release candidates are never release targets.

use std::collections::BTreeSet;

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

pub fn is_release(version: &str) -> bool {
    let parts: Vec<&str> = version.split('.').collect();
    (2..=3).contains(&parts.len()) && parts.iter().all(|p| digits(p))
}

pub type Key = [u64; 3];

pub fn key(version: &str) -> Key {
    let mut out = [0u64; 3];
    for (slot, part) in out.iter_mut().zip(version.split('.')) {
        *slot = part.parse().unwrap_or(0);
    }
    out
}

pub fn cmp(a: &str, b: &str) -> std::cmp::Ordering {
    key(a).cmp(&key(b)).then_with(|| a.cmp(b))
}

/// Unique versions, oldest first.
pub fn sort<I, S>(versions: I) -> Vec<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let set: BTreeSet<String> = versions.into_iter().map(|v| v.as_ref().to_string()).collect();
    let mut out: Vec<String> = set.into_iter().collect();
    out.sort_by(|a, b| cmp(a, b));
    out
}

/// 1.21.4 -> 1.21, 26.1.2 -> 26.1: hotfixes share a family.
pub fn family(version: &str) -> String {
    version.split('.').take(2).collect::<Vec<_>>().join(".")
}

pub fn families<I, S>(versions: I) -> Vec<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    sort(versions.into_iter().map(|v| family(v.as_ref())))
}

/// "1.21" for one version, "1.21–1.21.1" (en dash) for several. Used in titles.
pub fn span<S: AsRef<str>>(versions: &[S]) -> String {
    joined(versions, "–")
}

/// Like span, with a plain hyphen, for file names.
pub fn range_label<S: AsRef<str>>(versions: &[S]) -> String {
    joined(versions, "-")
}

fn joined<S: AsRef<str>>(versions: &[S], sep: &str) -> String {
    let ordered = sort(versions.iter().map(|v| v.as_ref()));
    match ordered.len() {
        0 => String::new(),
        1 => ordered[0].clone(),
        n => format!("{}{sep}{}", ordered[0], ordered[n - 1]),
    }
}

pub fn human_list<S: AsRef<str>>(versions: &[S]) -> String {
    let ordered = sort(versions.iter().map(|v| v.as_ref()));
    match ordered.len() {
        0 => String::new(),
        1 => ordered[0].clone(),
        2 => format!("{} and {}", ordered[0], ordered[1]),
        n => format!("{} and {}", ordered[..n - 1].join(", "), ordered[n - 1]),
    }
}

fn parse_part(part: &str) -> Option<(&str, &str)> {
    let (op, rest) = [">=", "<=", "==", ">", "<"]
        .iter()
        .find_map(|op| part.strip_prefix(op).map(|rest| (*op, rest)))
        .unwrap_or((">=", part));
    let pieces: Vec<&str> = rest.split('.').collect();
    if pieces.len() > 3 || !pieces.iter().all(|p| digits(p)) {
        return None;
    }
    Some((op, rest))
}

/// Err when a condition like ">=1.14.4 <26.1" cannot be read.
pub fn check_condition(condition: &str) -> Result<(), String> {
    for part in condition.split_whitespace() {
        if part != "*" && parse_part(part).is_none() {
            return Err(format!(
                "cannot read the version condition '{part}' (use e.g. >=1.20.5, <26.1, ==1.21)"
            ));
        }
    }
    Ok(())
}

/// True when the version meets every space-separated part of the condition.
/// An empty condition or "*" matches everything. A bare version means ">=".
/// Unreadable parts never match (conditions are checked when the config is read).
pub fn matches(version: &str, condition: &str) -> bool {
    for part in condition.split_whitespace() {
        if part == "*" {
            continue;
        }
        let Some((op, bound)) = parse_part(part) else { return false };
        let c = key(version).cmp(&key(bound));
        use std::cmp::Ordering::*;
        let ok = match op {
            ">=" => c != Less,
            "<=" => c != Greater,
            ">" => c == Greater,
            "<" => c == Less,
            _ => c == Equal,
        };
        if !ok {
            return false;
        }
    }
    true
}

/// True when b comes right after a in the full list of Minecraft releases. A release may only span
/// versions with no other Minecraft release between them, so "1.21.1–1.21.3" never skips 1.21.2.
pub fn adjacent(order: &[String], a: &str, b: &str) -> bool {
    match (order.iter().position(|v| v == a), order.iter().position(|v| v == b)) {
        (Some(i), Some(j)) => j == i + 1,
        _ => false,
    }
}

/// Minecraft versions named in free text (an old release title or file name), checked against known ones.
pub fn mentioned<S: AsRef<str>>(text: &str, known: &[S]) -> Vec<String> {
    let known: BTreeSet<&str> = known.iter().map(|k| k.as_ref()).collect();
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if !bytes[i].is_ascii_digit() || (i > 0 && bytes[i - 1].is_ascii_digit()) {
            i += 1;
            continue;
        }
        // \d+\.\d+(\.\d+)?
        let run = |mut j: usize| {
            let start = j;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            (j > start).then_some(j)
        };
        let mut end = None;
        if let Some(a) = run(i) {
            if a < bytes.len() && bytes[a] == b'.' {
                if let Some(b) = run(a + 1) {
                    end = Some(b);
                    if b < bytes.len() && bytes[b] == b'.' {
                        if let Some(c) = run(b + 1) {
                            end = Some(c);
                        }
                    }
                }
            }
        }
        match end {
            Some(e) => {
                let candidate = &text[i..e];
                if known.contains(candidate) {
                    found.push(candidate.to_string());
                }
                i = e;
            }
            None => i += 1,
        }
    }
    sort(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorting_handles_year_versions() {
        assert_eq!(sort(["26.1", "1.21.11", "1.21.2", "1.9", "26.1.1"]), ["1.9", "1.21.2", "1.21.11", "26.1", "26.1.1"]);
    }

    #[test]
    fn only_plain_releases() {
        for v in ["1.21", "1.21.1", "26.1.2"] {
            assert!(is_release(v), "{v}");
        }
        for v in ["1.21-pre1", "24w10a", "1.21.1-rc1", "1", "1.2.3.4", ""] {
            assert!(!is_release(v), "{v}");
        }
    }

    #[test]
    fn spans_and_labels() {
        assert_eq!(span(&["1.21.1", "1.21"]), "1.21–1.21.1");
        assert_eq!(range_label(&["1.21.1", "1.21"]), "1.21-1.21.1");
        assert_eq!(human_list(&["1.21", "1.21.1", "1.20.6"]), "1.20.6, 1.21 and 1.21.1");
        assert_eq!(families(["1.21.4", "1.21", "26.1.2"]), ["1.21", "26.1"]);
    }

    #[test]
    fn conditions() {
        assert!(matches("1.20.4", "<1.20.5"));
        assert!(!matches("1.20.5", "<1.20.5"));
        assert!(matches("1.20.5", "1.20.5"));
        assert!(matches("1.21", ">=1.14.4 <26.1"));
        assert!(!matches("26.1", ">=1.14.4 <26.1"));
        assert!(matches("1.21", "==1.21"));
        assert!(matches("1.21", ""));
        assert!(matches("1.21", "*"));
        assert!(check_condition(">=1.20.5 <26.1").is_ok());
        assert!(check_condition("~1.20").is_err());
    }

    #[test]
    fn adjacent_never_skips_a_release() {
        let order: Vec<String> = ["1.21", "1.21.1", "1.21.2"].iter().map(|s| s.to_string()).collect();
        assert!(adjacent(&order, "1.21", "1.21.1"));
        assert!(!adjacent(&order, "1.21", "1.21.2"));
    }

    #[test]
    fn versions_named_in_old_release_text() {
        let known = ["1.20.5", "1.21", "1.21.1", "26.1.2", "26.3"];
        assert_eq!(mentioned("ConfigStackMC v1.0.0-mc26.3 for 1.20.5–1.21.1 (26.1.2)", &known),
                   ["1.20.5", "1.21.1", "26.1.2", "26.3"]);
        assert_eq!(mentioned("Example-1.0.0-fabric-mc1.21.jar", &known), ["1.21"]);
        assert!(mentioned("v1.0.0 build 1.2", &known).is_empty());
    }
}
