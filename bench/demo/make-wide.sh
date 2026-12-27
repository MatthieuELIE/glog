#!/bin/sh
# Builds a history with fifteen open branches, wider than the Graph window at 97 columns.
# Usage: make-wide.sh [folder], /tmp/glog-wide by default.
set -e

. "$(dirname "$0")/fresh_repo.sh"
fresh_repo "${1:-/tmp/glog-wide}"

git config user.name "Ada Lovelace"
git config user.email "ada@example.com"

n=0

stamp() {
  n=$((n+1))
  d="2026-10-$(printf %02d $((n/3+1)))T$(printf %02d $((n%3*4+8))):00:00"
}

c() {
  stamp
  echo "$n" >> "$1.txt"
  git add -A
  GIT_AUTHOR_DATE="$d" GIT_COMMITTER_DATE="$d" git -c user.name="$2" commit -q -m "$3"
}

m() {
  stamp
  GIT_AUTHOR_DATE="$d" GIT_COMMITTER_DATE="$d" git merge -q --no-ff "$1" -m "$2"
}

b() {
  git switch -q -c "$1" "$2"
  c "$3" "$4" "$5"
  git switch -q main
}

again() {
  git switch -q "$1"
  c "$2" "$3" "$4"
  git switch -q main
}

c a "Ada Lovelace" "Initial commit"
c a "Ada Lovelace" "Add the command line parser"
c a "Ada Lovelace" "Read the config file"
git tag v0.1.0

b feature/search main~2 b "Grace Hopper" "Add a search prompt"
b feature/export main~1 e "Alan Turing" "Start the export module"
b fix/typo main d "Linus Torvalds" "Fix a typo in the help"
b feature/themes main~2 f "Margaret Hamilton" "Read a theme file"
b feature/mouse main~1 g "Dennis Ritchie" "Scroll with the mouse wheel"
b fix/unicode-width main h "Barbara Liskov" "Measure wide characters"
b feature/blame main~2 i "Ken Thompson" "Open a blame view"
b feature/filter main~1 j "Grace Hopper" "Filter the refs by name"
b chore/ci-cache main k "Alan Turing" "Cache the cargo registry"
b docs/faq main~2 l "Margaret Hamilton" "Answer the common questions"
b feature/stash main~1 o "Dennis Ritchie" "List the stashes"
b perf/lanes main p "Barbara Liskov" "Reuse the lane buffer"
b fix/resize main~2 q "Ken Thompson" "Redraw after a resize"
b feature/bisect main~1 r "Linus Torvalds" "Mark a commit good or bad"
b feature/reflog main s "Grace Hopper" "Read the reflog"
b docs/install main~2 t "Alan Turing" "Explain the install"

c a "Ada Lovelace" "Fix a crash on empty input"
c a "Ada Lovelace" "Document the keys"
m fix/typo "Merge pull request #13 from fix/typo"

again docs/install t "Alan Turing" "Add the Homebrew steps"
again feature/reflog s "Grace Hopper" "Show the reflog entries"
again feature/bisect r "Linus Torvalds" "Jump to the next candidate"
again fix/resize q "Ken Thompson" "Keep the selection on resize"
again perf/lanes p "Barbara Liskov" "Skip the hidden lanes"
again feature/stash o "Dennis Ritchie" "Show a stash in the graph"
again docs/faq l "Margaret Hamilton" "Add a troubleshooting entry"
again chore/ci-cache k "Alan Turing" "Key the cache on the lockfile"
again feature/filter j "Grace Hopper" "Hide the remote refs"
again feature/blame i "Ken Thompson" "Colour the blame by age"
again fix/unicode-width h "Barbara Liskov" "Pad after a wide character"
again feature/mouse g "Dennis Ritchie" "Select a commit with a click"
again feature/themes f "Margaret Hamilton" "Apply the theme colours"
again feature/export e "Alan Turing" "Export to JSON"
again feature/search b "Grace Hopper" "Highlight matches"

c a "Ada Lovelace" "Bump the dependencies"
c a "Ada Lovelace" "Prepare release 0.2.0"
git tag v0.2.0

git update-ref refs/remotes/origin/main main
git update-ref refs/remotes/origin/feature/export feature/export
git update-ref refs/remotes/origin/feature/search feature/search
