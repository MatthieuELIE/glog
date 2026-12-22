# glog

A coloured git log graph for the terminal that never changes the repository: every branch, remote and tag in one scrollable view.

![The glog view on a repository with a feature branch, merged pull requests and remote branches: coloured branch pills, grey remote pills and yellow tag pills, a 15-cell author column, and the selected commit in the middle of the history on a soft background with a bold subject](docs/images/graph.png)

## Install

On a Mac with Apple Silicon, through [Homebrew](https://brew.sh):

```sh
brew install matthieuelie/tap/glog
```

Keep the full name: a plain `brew install glog` installs Google's logging library. Elsewhere, build it with Rust:

```sh
cargo install --locked --git https://github.com/MatthieuELIE/glog --tag v0.1.4
```

This puts `glog` in `~/.cargo/bin`. From a clone, run `cargo install --locked --path .` instead.
It is developed on macOS and tested on Linux; it has not been tried on Windows.

## Usage

Run `glog` in a git repository. It reads the current folder and never changes the repository. It opens while the history is still loading.

The last row is a permanent status line, aligned to the right one column from the edge, with three pieces of information: the name of the repository, the branch of HEAD in a bold pill (the short hash when HEAD is detached), and the position of the selected commit among the commits loaded, like `glog   main   42/1,204`. The position ends with `…` while git is still reading, and the total keeps growing until it is done. If git fails, the first line of its message shows in red on the left of the row, shortened with `…` to the room left by the status line; the search input takes its place while you type. On a narrow terminal the repository goes first, then the branch, and the position always stays.

The repository name is the folder of the main repository, also from a subfolder or a linked worktree, and the folder name without `.git` for a bare repository. The repository and the branch are read once at launch and do not follow a checkout made elsewhere. This needs git 2.31 or later.

The search looks at the subject, the author, the hash and the ref names of each commit.

`Enter` opens the detail panel on the selected commit. With the panel open, `j`, `k`, `h`, `l`, `g`, `G`, `Ctrl+d` and `Ctrl+u` scroll its diff instead, and `J` and `K` move the selection.

| Key      | Action                                                          |
| -------- | --------------------------------------------------------------- |
| `j`      | Move the selection down, or scroll the diff down with the panel open |
| `k`      | Move the selection up, or scroll the diff up with the panel open |
| `h`      | Scroll the graph left, or the diff left with the panel open     |
| `l`      | Scroll the graph right, or the diff right with the panel open   |
| `g`      | Select the first commit, or scroll to the top of the diff       |
| `G`      | Select the last loaded commit, or scroll to the bottom of the diff |
| `Ctrl+d` | Move the selection down half a page, or scroll the diff down half a page |
| `Ctrl+u` | Move the selection up half a page, or scroll the diff up half a page |
| `/`      | Search for a commit                                             |
| `n`      | Select the next match                                           |
| `N`      | Select the previous match                                       |
| `Enter`  | Open the detail panel on the selected commit, or close it       |
| `J`      | Move the selection down with the panel open                     |
| `K`      | Move the selection up with the panel open                       |
| `y`      | Copy the hash of the selected commit                            |
| `Esc`    | Close the input or the panel, or clear the search               |
| `q`      | Quit                                                            |
| `Ctrl+C` | Quit                                                            |

`glog --help` prints the same keys, and `glog --version` the installed version.

## Showing part of the history

Give `glog` git revisions to show only the commits they keep, with all their badges:

```sh
glog feature ^main
glog main..feature
```

To review a branch, `--stack` shows its Stack: the commits of the branch that the remote default branch, the one `origin/HEAD` points to, does not have. With a value it is that branch, without one it is HEAD:

```sh
glog --stack feature
glog --stack
```

The status line then reads `stack` followed by the branch, or by the short hash of a detached HEAD. `--stack` cannot be combined with revisions, and a repository without `origin/HEAD` makes it exit with the message of `git`. A Stack that keeps no commit, like the one of the default branch itself, makes `glog` exit with `glog: no commits match stack <head>`.

Without a revision, `glog` shows the whole history. A revision `git` does not know, or a filter that keeps no commit, makes `glog` exit with a message before the screen opens.

The bottom of a filter leaves an open line: the lane of a kept commit whose parent is left out stays open down to the last row, to show that the history goes on below. The position, `g`, `G` and the search only cover the kept commits.

## Reading the graph

- `●` is a commit and `○` is HEAD.
- Each lane, a line of history that branches off and merges back, has its own colour.
- The graph takes at most a quarter of the terminal width. When lanes are hidden, the two cells on that edge of the graph fade to dark grey, on the left or the right: `h` and `l` scroll the graph one lane at a time.

  ![The glog view on a repository with more open branches than the graph can show: coloured lanes fill the graph, the lane on its left edge and the nodes on its right edge are dark grey, and the selected commit is on the last row](docs/images/faded-edge.png)

- The graph follows the selected commit: when the selection changes, the graph shifts just enough to show the commit's node, and stays put when the node is already visible. `h` and `l` are for looking around, even past the node, until the next change of selection.
- Badges are pills, a name on a coloured background, and name the refs on a commit: local branches in their lane's colour, remote branches in grey, and tags in yellow with a `◆`. The branch HEAD is on is the first pill, in bold; a detached HEAD shows a bold `HEAD` pill instead.
- Colour is kept for the graph and the badges: the hash and the date are the dimmest text, the author is a step lighter and the subject is the lightest. The selected row has a soft background and a bold subject.

## Requirements

- `git` in the `PATH`
- a terminal with truecolor support
- Rust 1.89 or later to build it

## License

MIT, see [LICENSE](LICENSE).
