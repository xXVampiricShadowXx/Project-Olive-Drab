//! Repository documentation checks, run by the existing workspace test job.
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::LazyLock;

#[path = "markdown_links/cases.rs"]
mod cases;
#[path = "markdown_links/validation.rs"]
mod validation;
use validation::validate;

static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[([^\]]+)\]\(([^)]*)\)").unwrap());
static HEADING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^#{1,6}\s+(.+?)\s*#*\s*$").unwrap());
static EXPLICIT_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"<[^>]+\b(?:id|name)=["']([^"']+)["']"#).unwrap());
static HTML_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]*>").unwrap());
// Keep hyphens, underscores and combining marks, including in non-English headings.
static PUNCTUATION_OR_SYMBOL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[[\p{P}\p{S}]--[_-]]").unwrap());

fn link_targets(text: &str) -> impl Iterator<Item = &str> {
    LINK.captures_iter(text).map(|m| m.get(2).unwrap().as_str())
}

fn heading_anchor(heading: &str) -> String {
    let labels = LINK.replace_all(heading, "$1");
    let plain = HTML_TAG.replace_all(&labels, "").to_lowercase();
    PUNCTUATION_OR_SYMBOL
        .replace_all(&plain, "")
        .replace(' ', "-")
}

fn anchors(text: &str) -> HashSet<String> {
    let mut anchors = HashSet::new();
    let mut counts = HashMap::new();
    let mut fence = None;
    // Match Python's splitlines, including CR-only files and Unicode line separators.
    for line in text.split([
        '\n', '\r', '\u{b}', '\u{c}', '\u{1c}', '\u{1d}', '\u{1e}', '\u{85}', '\u{2028}',
        '\u{2029}',
    ]) {
        let trimmed = line.trim_start();
        let marker = ["```", "~~~"]
            .into_iter()
            .find(|marker| trimmed.starts_with(marker));
        if let Some(marker) = marker {
            if fence == Some(marker) {
                fence = None;
            } else if fence.is_none() {
                fence = Some(marker);
            }
            continue;
        }
        if fence.is_some() {
            continue;
        }
        anchors.extend(EXPLICIT_ID.captures_iter(line).map(|m| m[1].to_owned()));
        if let Some(heading) = HEADING.captures(line) {
            let base = heading_anchor(&heading[1]);
            let count = counts.entry(base.clone()).or_insert(0);
            anchors.insert(if *count == 0 {
                base
            } else {
                format!("{base}-{count}")
            });
            *count += 1;
        }
    }
    anchors
}

#[test]
fn repository_markdown_links_resolve() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let failures = validate(&root);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
