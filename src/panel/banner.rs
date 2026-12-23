/// What the diff says happens to a file besides its lines and its name.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    New,
    Deleted,
    Mode { old: String, new: String },
}

/// The file a part of the diff is about, read from the lines git writes before its first hunk.
#[derive(Clone, Debug, PartialEq)]
pub struct Banner {
    /// The path of the file, the new one of a rename, as git wrote it.
    pub path: String,
    /// The path the file had, when the commit renames it.
    pub old_path: Option<String>,
    pub change: Option<Change>,
}

const TECHNICAL_PREFIXES: [&str; 14] = [
    "index ",
    "--- ",
    "+++ ",
    "old mode ",
    "new mode ",
    "new file mode ",
    "deleted file mode ",
    "mode ",
    "similarity index ",
    "rename from ",
    "rename to ",
    "copy from ",
    "copy to ",
    "Binary files ",
];

/// Whether `line`, met outside a hunk, is one git writes for its own use.
pub fn is_technical(line: &str) -> bool {
    line == "---" || TECHNICAL_PREFIXES.iter().any(|prefix| line.starts_with(prefix))
}

pub fn is_file_header(line: &str) -> bool {
    ["diff --git ", "diff --cc ", "diff --combined "]
        .iter()
        .any(|prefix| line.starts_with(prefix))
}

/// `side` of a `diff --git` line without its `a/` or `b/`, inside the quotes when git quoted it.
fn unprefixed(side: &str, prefix: &str) -> Option<String> {
    if let Some(quoted) = side.strip_prefix('"') {
        return Some(format!("\"{}", quoted.strip_prefix(prefix)?));
    }

    side.strip_prefix(prefix).map(str::to_string)
}

/// The path both halves of `a/path b/path` name, or nothing when they differ.
fn single_path(sides: &str) -> Option<String> {
    let middle = sides.len() / 2;
    if sides.as_bytes().get(middle) != Some(&b' ') {
        return None;
    }

    let old = unprefixed(&sides[..middle], "a/")?;
    let new = unprefixed(&sides[middle + 1..], "b/")?;

    (old == new).then_some(new)
}

fn header_path(header: &str) -> String {
    if let Some(sides) = header.strip_prefix("diff --git ") {
        return single_path(sides).unwrap_or_else(|| sides.to_string());
    }

    header.splitn(3, ' ').last().unwrap_or_default().to_string()
}

/// The banner a `diff --git`, `diff --cc` or `diff --combined` line opens.
pub fn open_banner(header: &str) -> Banner {
    Banner {
        path: header_path(header),
        old_path: None,
        change: None,
    }
}

/// Reads `mode 100644,100644..100755`, the change of mode of a combined diff, from its first parent's mode.
fn combined_mode(modes: &str) -> Option<Change> {
    let (parents, new) = modes.split_once("..")?;
    let (old, _) = parents.split_once(',')?;
    if old == new {
        return None;
    }

    Some(Change::Mode {
        old: old.to_string(),
        new: new.to_string(),
    })
}

fn with_new_mode(change: Option<Change>, mode: &str) -> Option<Change> {
    let Some(Change::Mode { old, .. }) = change else {
        return change;
    };

    Some(Change::Mode { old, new: mode.to_string() })
}

fn read_change(change: Option<Change>, line: &str) -> Option<Change> {
    if line.starts_with("new file mode ") {
        return Some(Change::New);
    }

    if line.starts_with("deleted file mode ") {
        return Some(Change::Deleted);
    }

    if let Some(old) = line.strip_prefix("old mode ") {
        return Some(Change::Mode {
            old: old.to_string(),
            new: String::new(),
        });
    }

    if let Some(new) = line.strip_prefix("new mode ") {
        return with_new_mode(change, new);
    }

    if let Some(modes) = line.strip_prefix("mode ") {
        return combined_mode(modes);
    }

    change
}

/// The banner with what one of git's technical lines adds to it.
pub fn amend(banner: Banner, line: &str) -> Banner {
    if let Some(old) = line.strip_prefix("rename from ").or_else(|| line.strip_prefix("copy from ")) {
        return Banner {
            old_path: Some(old.to_string()),
            ..banner
        };
    }

    if let Some(new) = line.strip_prefix("rename to ").or_else(|| line.strip_prefix("copy to ")) {
        return Banner {
            path: new.to_string(),
            ..banner
        };
    }

    Banner {
        change: read_change(banner.change, line),
        ..banner
    }
}
