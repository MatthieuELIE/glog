# Sourced by the make-*.sh scripts. The user's git config signs commits, which would change the hashes.
# git reads the ignore file of XDG_CONFIG_HOME even without a global config.
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 XDG_CONFIG_HOME=/dev/null TZ=Europe/Paris
unset CDPATH GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL

# Exits when $1 holds something and lacks $2, the mark of the script $3.
refuse_foreign_folder() {
  if [ ! -e "$1" ] || [ -e "$2" ]; then
    return
  fi

  if [ -d "$1" ] && [ -z "$(ls -A "$1")" ]; then
    return
  fi

  echo "$1 was not created by $3: move it away, then run the script again" >&2
  exit 1
}

# Enters a new empty repository at $1, in place of the one an earlier run of the same script left there.
fresh_repo() {
  script=$(basename "$0")
  mark="$1/.git/created-by-$script"

  refuse_foreign_folder "$1" "$mark" "$script"

  if [ -e "$mark" ]; then
    rm -rf "$1"
  fi

  git init -q -b main "$1"
  touch "$mark"
  cd "$1"
}
