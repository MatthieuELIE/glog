use unicode_width::UnicodeWidthStr;

use crate::visible::reveal;

use super::numstat::{FileCount, splits};

/// What the file list says in place of the counters of a binary file.
pub const BINARY: &str = "binary";

/// The widest name and the widest counters of the file list, kept as the files arrive so that no frame walks them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Widest {
    pub name: usize,
    pub counters: usize,
}

/// The name a file is shown under, with both paths of a rename.
pub fn shown_name(old_path: Option<&str>, path: &str) -> String {
    let Some(old) = old_path else {
        return reveal(path);
    };

    reveal(&format!("{old} → {path}"))
}

/// The added then the removed counter as written, a null one left out.
pub fn counter_texts((added, removed): (usize, usize)) -> [Option<String>; 2] {
    [(added > 0).then(|| format!("+{added}")), (removed > 0).then(|| format!("-{removed}"))]
}

fn counters_width(counts: Option<(usize, usize)>) -> usize {
    let Some(counts) = counts else {
        return BINARY.width();
    };

    counter_texts(counts).into_iter().flatten().collect::<Vec<_>>().join(" ").width()
}

pub fn widen(widest: Widest, file: &FileCount) -> Widest {
    Widest {
        name: widest.name.max(shown_name(file.old_path.as_deref(), &file.path).width()),
        counters: widest.counters.max(counters_width(file.counts)),
    }
}

/// The widths once the file named `path` is made whole again, its name then wider than the rename it was read as.
pub fn widen_rejoined(widest: Widest, files: &[FileCount], path: &str) -> Widest {
    if !splits(files, path) {
        return widest;
    }

    Widest {
        name: widest.name.max(shown_name(None, path).width()),
        ..widest
    }
}
