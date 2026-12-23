/// The counters of one file of the commit, as `git show --numstat` gives them.
#[derive(Clone, Debug, PartialEq)]
pub struct FileCount {
    /// The path of the file in the commit, the new one of a rename.
    pub path: String,
    /// The path the file had, when the commit renames it.
    pub old_path: Option<String>,
    /// The added and the removed lines, or none for a binary file.
    pub counts: Option<(usize, usize)>,
}

fn parse_counts(added: &str, removed: &str) -> Option<Option<(usize, usize)>> {
    if (added, removed) == ("-", "-") {
        return Some(None);
    }

    Some(Some((added.parse().ok()?, removed.parse().ok()?)))
}

/// One side of a rename written `prefix{middle => middle}suffix`, an empty middle leaving no doubled or leading slash.
fn joined(prefix: &str, middle: &str, suffix: &str) -> String {
    if middle.is_empty() {
        return format!("{prefix}{}", suffix.trim_start_matches('/'));
    }

    format!("{prefix}{middle}{suffix}")
}

/// The prefix and the old middle around the brace that opens a rename, which starts a path component.
fn split_opening(left: &str) -> Option<(&str, &str)> {
    if let Some(slash) = left.rfind("/{") {
        return Some((&left[..=slash], &left[slash + 2..]));
    }

    left.strip_prefix('{').map(|old| ("", old))
}

/// The new middle and the suffix around the brace that closes a rename, which ends a path component.
fn split_closing(right: &str) -> Option<(&str, &str)> {
    if let Some(brace) = right.find("}/") {
        return Some((&right[..brace], &right[brace + 1..]));
    }

    right.strip_suffix('}').map(|new| (new, ""))
}

/// The two paths of a rename git wrote with braces, which it only does when they share a prefix or a suffix.
fn parse_braced(left: &str, right: &str) -> Option<(String, String)> {
    let (prefix, old) = split_opening(left)?;
    let (new, suffix) = split_closing(right)?;
    if prefix.is_empty() && suffix.is_empty() {
        return None;
    }

    Some((joined(prefix, old, suffix), joined(prefix, new, suffix)))
}

/// The old and the new path of a rename, or nothing when `path` names a single file.
fn parse_rename(path: &str) -> Option<(String, String)> {
    let (left, right) = path.split_once(" => ")?;

    parse_braced(left, right).or_else(|| Some((left.to_string(), right.to_string())))
}

fn file_count(path: &str, counts: Option<(usize, usize)>) -> FileCount {
    let (old_path, path) = match parse_rename(path) {
        Some((old, new)) => (Some(old), new),
        None => (None, path.to_string()),
    };

    FileCount { path, old_path, counts }
}

/// Reads a `--numstat` line, or nothing when the line is not one.
pub fn parse_numstat(line: &str) -> Option<FileCount> {
    let mut fields = line.splitn(3, '\t');
    let counts = parse_counts(fields.next()?, fields.next()?)?;

    Some(file_count(fields.next()?, counts))
}
