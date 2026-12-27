#!/bin/sh
# Builds a realistic history: feature branches, merged pull requests, tags and remote refs.
# Usage: make-real.sh [folder], /tmp/glog-real by default.
set -e

. "$(dirname "$0")/fresh_repo.sh"
fresh_repo "${1:-/tmp/glog-real}"

git config user.name "Ada Lovelace"
git config user.email "ada@example.com"

n=0

c() {
  n=$((n+1))
  echo "$n" >> "$1.txt"
  git add -A
  d="2026-10-$(printf %02d $((n+1)))T12:00:00"
  GIT_AUTHOR_DATE="$d" GIT_COMMITTER_DATE="$d" git commit -q -m "$2"
}

m() {
  n=$((n+1))
  d="2026-10-$(printf %02d $((n+1)))T12:00:00"
  GIT_AUTHOR_DATE="$d" GIT_COMMITTER_DATE="$d" git merge -q --no-ff "$1" -m "$2"
}

c a "Initial commit"
c a "Add the command line parser"
c a "Read the config file"
git tag v0.1.0

git switch -q -c feature/search
c b "Add a search prompt"
c b "Highlight matches"

git switch -q main
c a "Fix a crash on empty input"
m feature/search "Merge pull request #12 from feature/search"

git switch -q -c fix/typo
c d "Fix a typo in the help"

git switch -q main
c a "Document the keys"
m fix/typo "Merge pull request #13 from fix/typo"

git switch -q -c feature/export
c e "Start the export module"
c e "Export to JSON"

git switch -q main
c a "Bump the dependencies"
c a "Prepare release 0.2.0"
git tag v0.2.0

git update-ref refs/remotes/origin/main main
git update-ref refs/remotes/origin/feature/export feature/export
git update-ref refs/remotes/origin/fix/typo fix/typo
