#!/usr/bin/env bash
# Builds a stress case for drawing: a detached HEAD, many branches and an octopus merge.
# Usage: make-demo.sh [folder], /tmp/glog-demo by default.
set -euo pipefail

. "$(dirname "$0")/fresh_repo.sh"
fresh_repo "${1:-/tmp/glog-demo}"

n=0

stamp() {
  n=$((n+1))
  export GIT_AUTHOR_DATE="2026-0$(( (n/28)%9+1 ))-$(printf %02d $(( n%28+1 ))) 10:00:00"
  export GIT_COMMITTER_DATE="$GIT_AUTHOR_DATE"
}

commit() {
  stamp
  echo "$2" > "file-$n.txt"
  git add .
  git -c user.name="$1" -c user.email=x@y commit -q -m "$2"
}

merge() {
  local author=$1 message=$2
  shift 2

  stamp
  git -c user.name="$author" -c user.email=x@y merge -q --no-ff -m "$message" "$@"
}

commit Alice "init project"
commit Alice "add readme"
git tag v0.1

git checkout -q -b long-lived HEAD~1
commit Bob "start long-lived refactor"

git checkout -q main
git checkout -q -b feature/a
commit Carol "feature a: first step"
commit Carol "feature a: second step"

git checkout -q main
git checkout -q -b feature/b
commit Dave "feature b: only commit"

git checkout -q long-lived
commit Bob "long-lived: keep going"

git checkout -q main
commit Alice "fix typo on main"
merge Alice "Merge branch 'feature/a'" feature/a

git checkout -q -b feature/c
commit Eve "feature c: tweak"

git checkout -q main
git checkout -q -b feature/d
commit Frank "feature d: tweak"

git checkout -q main
merge Alice "Octopus merge b, c and d" feature/b feature/c feature/d
git -c user.name=Alice -c user.email=x@y tag -a v1.0 -m "release 1.0"

git checkout -q long-lived
commit Bob "long-lived: almost done"

git checkout -q main
merge Alice "Merge branch 'long-lived'" long-lived

git update-ref refs/remotes/origin/main main
git update-ref refs/remotes/origin/feature/a feature/a
git symbolic-ref refs/remotes/origin/HEAD refs/remotes/origin/main

commit Alice "local commit not pushed yet"

git checkout -q -b wip/experiment HEAD~2
commit Grace "experiment on an old base"

git checkout -q --detach HEAD~1
commit Grace "detached commit, no branch"
