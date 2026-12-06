use super::{anchors, link_targets};
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

fn documents(
    dir: &Path,
    root: &Path,
    cargo_scratch: &Path,
    found: &mut Vec<PathBuf>,
) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let path = entry.path();
        if name == ".git"
            || name == "node_modules"
            || (dir == root && name == "target")
            || path == cargo_scratch
        {
            continue;
        }
        if entry.file_type()?.is_dir() {
            documents(&path, root, cargo_scratch, found)?;
        } else if name.to_string_lossy().ends_with(".md") && !path.is_dir() {
            found.push(path);
        }
    }
    Ok(())
}

fn unquote(value: &str) -> String {
    let mut bytes = value.bytes();
    let mut decoded = Vec::with_capacity(value.len());
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let mut next = bytes.clone();
            let mut hex = || char::from(next.next()?).to_digit(16);
            if let (Some(hi), Some(lo)) = (hex(), hex()) {
                decoded.push((16 * hi + lo) as u8);
                bytes = next;
                continue;
            }
        }
        decoded.push(byte);
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

// Return the path and fragment for the same schemes urllib checked locally.
fn local_target(target: &str) -> Option<(&str, &str)> {
    let mut rest = target;
    if let Some((scheme, tail)) = target.split_once(':')
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"+-.".contains(&b))
    {
        if matches!(
            scheme.to_ascii_lowercase().as_str(),
            "http" | "https" | "mailto" | "tel"
        ) {
            return None;
        }
        rest = tail;
    }
    let (path, fragment) = rest.split_once('#').unwrap_or((rest, ""));
    let path = path.split('?').next().unwrap();
    let path = match path.strip_prefix("//") {
        Some(authority) => authority.find('/').map_or("", |i| &authority[i..]),
        None => path,
    };
    Some((path, fragment))
}

// canonicalize requires an existing target. Resolve missing tails as well, so
// symlinks and ".." cannot hide a repository escape behind a missing name.
fn resolve(path: &Path, links: u8) -> Option<PathBuf> {
    if let Ok(existing) = path.canonicalize() {
        return Some(existing);
    }
    if links > 40 {
        return None;
    }
    let mut resolved = PathBuf::new();
    for component in path.components() {
        match component {
            Component::ParentDir => {
                resolved.pop();
            }
            Component::Normal(name) => {
                resolved.push(name);
                if let Ok(link) = fs::read_link(&resolved) {
                    resolved.pop();
                    resolved = resolve(&resolved.join(link), links + 1)?;
                }
            }
            _ => resolved.push(component.as_os_str()),
        }
    }
    Some(resolved)
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

pub(super) fn validate(root: &Path) -> Vec<String> {
    let root = root.canonicalize().expect("resolve repository root");
    let mut paths = Vec::new();
    // Custom Cargo target directories can put temporary test fixtures inside the checkout.
    let cargo_scratch = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .canonicalize()
        .expect("resolve Cargo test scratch directory");
    documents(&root, &root, &cargo_scratch, &mut paths).expect("list repository Markdown files");
    paths.sort();
    let mut failures = Vec::new();
    let mut cache = HashMap::new();
    for document in paths {
        if document.is_symlink() && !document.canonicalize().is_ok_and(|p| p.starts_with(&root)) {
            failures.push(format!(
                "{}: Markdown file does not resolve inside repository",
                document.display()
            ));
            continue;
        }
        for raw in link_targets(&read(&document)) {
            let target = raw
                .trim()
                .trim_matches(['<', '>'])
                .replace(['\t', '\r', '\n'], "");
            let Some((path, fragment)) =
                local_target(target.trim_start_matches(|c: char| c <= ' '))
            else {
                continue;
            };
            let candidate = if path.is_empty() {
                Some(document.clone())
            } else {
                resolve(&document.parent().unwrap().join(unquote(path)), 0)
            };
            let reason = match candidate {
                None => "missing target",
                Some(p) if !p.starts_with(&root) => "link escapes repository",
                Some(p) if !p.exists() => "missing target",
                Some(_) if fragment.is_empty() => continue,
                Some(p)
                    if !p.is_file()
                        || !p
                            .extension()
                            .is_some_and(|ext| ext.eq_ignore_ascii_case("md")) =>
                {
                    "fragment target is not Markdown"
                }
                Some(p) => {
                    if cache
                        .entry(p.clone())
                        .or_insert_with(|| anchors(&read(&p)))
                        .contains(&unquote(fragment))
                    {
                        continue;
                    }
                    "missing fragment"
                }
            };
            failures.push(format!("{}: {reason}: {raw}", document.display()));
        }
    }
    failures
}
