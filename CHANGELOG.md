# Changelog

Notable changes to `glog`, most recent first.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Fixed

- With the detail panel open, keys stay fast while a commit of several thousand files loads: the slowest one took up to 45 ms on 5,000 changes of permissions, and now takes under 16 ms.

## [0.3.0] - 2026-12-28

### Changed

- The detail panel opens in a thin rounded frame that sets it apart from the list. Under 100 columns, where it covers the whole list, it has a blank row at the top and at the bottom instead.
- The header of the detail panel starts with the commit subject in bold, on two lines at most before it ends with `…`, followed by one `author · date · hash` line with the short date of the list and a blank line. The hash is shown in full when the line has the room, and cut to 7 characters otherwise. An author too long to leave room for those 7 characters ends with `…`.
- The file list of the detail panel opens with the number of files and the total of their counters, then gives each file its added lines in green and its removed lines in red, aligned, without the zero counters. A binary file shows `binary`, a rename both its names, a path too long for the panel is cut at its start, and an accented name reads as it is. When the limit of 10,000 lines cuts the list, it opens with the number of files read and no total, like `9998+ files`. The commit message above the list takes the main text colour.
- While the diff in the detail panel scrolls, the banner of the file being read stays under the header, in place of the first line on screen, until the next file's banner is reached.
- Each file of the diff in the detail panel opens on a blank line and a full-width banner, its name in bold on the left and its counters on the right, in place of git's `diff --git`, `index`, `---`, `+++`, similarity and mode lines. The banner reads `a.txt → d/c.txt` for a rename, says `new` or `deleted` after the name, `binary` in place of the counters and `mode 100644 → 100755` for a change of permissions, and cuts a path too long for it at its start. `h` and `l` leave it in place.
- Added lines of the diff in the detail panel have a dark green background and removed lines a dark red one, across the whole width of the panel.
- Each line of code of the diff in the detail panel shows its line number, the old one for a removed line and the new one for the others, in a column that widens with the numbers. A `@@` line reads `⋯` followed by the function git names. In a conflicted merge only the lines present in the result have a number.
- With the detail panel open, `h` and `l` slide the code only: numbers, signs, file banners, `⋯` lines, commit message and file list stay in place, and the scroll stops when the end of the widest line of code reaches the right edge.
- When git fails to show a commit, a message wider than the detail panel goes on the next lines, broken between words, instead of being cut at the right edge.

## [0.2.0] - 2026-12-23

### Added

- `Enter` opens a detail panel on the selected commit, and `Enter` or `Esc` closes it. With the panel open, `j`, `k`, `h`, `l`, `g`, `G`, `Ctrl+d` and `Ctrl+u` scroll its diff, and `J` and `K` move the selection.
- `y` copies the hash of the selected commit to the clipboard.
- Each release carries a binary for macOS on Apple Silicon, which `brew install matthieuelie/tap/glog` installs.
- A Ref filter: `glog feature ^main` or `glog main..feature` shows only the commits those git revisions keep, with all their badges. `glog --help` and the README describe it.
- `glog --stack feature` shows the Stack of `feature`, its commits minus those of the remote default branch, and `glog --stack` alone the Stack of the branch of HEAD. The status line reads `stack` followed by its head. `glog --help` and the README describe it.

### Changed

- The status line ends one column before the right edge of the terminal, so the position no longer touches it.

### Fixed

- Opening a repository no longer runs the `gpg.program` its git config names, and no longer downloads missing objects from its remote.
- A git that prints many warnings no longer blocks the reading of the history, an error while reading it shows on the last row, and a commit subject is cut at 64 KB with `… [line truncated]`.
- Invisible and bidirectional format characters in a subject or an author show as their code point, like `<U+202E>`, a tab in a subject shows as a space, and a cut text always ends with its `…`.
- `glog docs` and `glog --stack docs` open a branch named like a folder or a file of the repository, and `glog README.md` fails with git's message instead of showing a graph of the wrong commits.
- A stash, a git note or any other ref like `refs/pull/1/head` no longer adds commits to the graph: `glog` shows only the commits of branches, remote branches and tags.
- When git fails after the screen opens, the first line of its message shows in red on the left of the last row, and the status line keeps the repository, the branch and the position on the right instead of being pushed to the left.
- Invisible and bidirectional format characters in a branch or tag name show as their code point, like `<U+202E>`, so a ref cannot pass for another one.

## [0.1.4] - 2026-11-17

### Changed

- `glog --help` says that `Esc` closes the search input, or clears the search.
- Nine indirect dependencies take their latest patch version.

## [0.1.3] - 2026-11-13

### Added

- `/` opens a search input on the left of the status line, and `Enter` selects the first commit after the selection, wrapping around, whose subject, author, hash or ref names contain the query. `n` and `N` select the next and the previous match, wrapping around, and `Esc` clears the search.

### Changed

- The status line on the last row is permanent, from launch to exit, and the list keeps the same height: it shows the repository name, the branch of HEAD (the short hash when detached) and the position of the selected commit on the commits loaded, like `42/1,204`, with a `…` while git reads, and `loading… N commits` is gone. A git failure still shows in red in its place.
- The graph follows the selected commit: when the selection changes, it shifts just enough to show the commit's node, and `h` and `l` still scroll it freely until the next change of selection.
- The graph takes at most a quarter of the terminal width instead of a third, which leaves more room to the subject.
- The author column has a width of fifteen cells instead of twenty.
- When lanes are hidden, the two cells on that edge of the graph fade to dark grey instead of a dimmed `…`.
- Badges are pills, a name on a coloured background instead of between brackets: local branches in their lane's colour, remote branches in grey, tags in yellow.
- On a branch, HEAD no longer has its own `[HEAD]` badge: the pill of its branch is first and in bold. A detached HEAD shows a bold `HEAD` pill.
- The hash and the date are the dimmest text, the author is a step lighter and the subject is the lightest: colour is kept for the graph and the badges.
- The selected row has a softer background and a bold subject.

## [0.1.2] - 2026-11-11

### Added

- `g` selects the first commit and `G` the last one loaded, `Ctrl+d` and `Ctrl+u` move half a page down and up.
- The view opens while the history is still loading, with a status line on the last row that counts the commits read, or shows git's error if it fails partway.
- `glog: reading history…` on stderr when the first commits take more than half a second to arrive.

### Changed

- The date is a compact relative time on four cells (`now`, `42m`, `5h`, `12d`, `3mo`, `2y`) instead of git's `3 days ago`.
- The author column has a fixed width of twenty cells, and a longer name ends with `…`.
- A large history opens much faster and uses far less memory: on 1.1 million commits, the first frame comes in under 2 s instead of over 10 s, a key answers in about 2 ms instead of seconds, and memory stays under 200 MB instead of over 1 GB.

### Fixed

- Two commits sharing their first seven hash characters are no longer taken for the same commit, which could link a commit to the wrong parent.

## [0.1.1] - 2026-11-09

### Added

- `h` and `l` scroll the graph one lane left or right.
- A dimmed `…` on the left or right edge of the graph when lanes are hidden on that side.

### Changed

- The graph takes at most a third of the terminal width.
- The selected row stands out more, on a lighter background (Surface1 instead of Surface0).

## [0.1.0] - 2026-11-09

### Added

- A graph of every ref in the repository, branches, remotes and tags.
- One colour per lane, so a branch can be followed from where it starts to where it merges.
- Badges on each commit for local branches, dimmed remote branches and tags (`◆`, in yellow).
- Aligned columns for the graph, the hash, the date, the author and the message.
- `j` and `k` move the selection, `q` and `Ctrl+C` quit.
- A one-line error on stderr outside a repository (git's own message), in a repository with no commit, and for an unknown argument.
- `glog --version` prints the version, and `glog --help` the usage and the keys, from any folder.

[0.3.0]: https://github.com/MatthieuELIE/glog/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/MatthieuELIE/glog/compare/v0.1.4...v0.2.0
[0.1.4]: https://github.com/MatthieuELIE/glog/compare/v0.1.3...v0.1.4
[0.1.3]: https://github.com/MatthieuELIE/glog/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/MatthieuELIE/glog/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/MatthieuELIE/glog/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/MatthieuELIE/glog/releases/tag/v0.1.0
