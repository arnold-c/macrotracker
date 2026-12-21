#!/usr/bin/env bash
# Checks a release version before anything is published (`just release`)
# and again before anything is built (.github/workflows/release.yml;
# docs/releases.md). It must be X.Y.Z and newer than every other release:
# Android derives its versionCode from it and refuses an update whose code
# is not higher. The release being checked may already exist, so the
# workflow can be rerun for it.
#
# usage: packaging/release-version.sh <X.Y.Z>
# Needs gh, signed in, with GH_REPO set or run inside the repository.
set -euo pipefail

version="${1:-}"
semver='^[0-9]+\.[0-9]+\.[0-9]+$'
if ! [[ "$version" =~ $semver ]]; then
  echo "release-version.sh: '$version' is not a version like 1.2.3" >&2
  exit 1
fi

# Succeeds when version $1 is newer than version $2.
newer() {
  local a b i
  IFS=. read -r -a a <<<"$1"
  IFS=. read -r -a b <<<"$2"
  for i in 0 1 2; do
    if ((10#${a[i]} != 10#${b[i]})); then
      ((10#${a[i]} > 10#${b[i]}))
      return
    fi
  done
  return 1
}

tags="$(gh release list --limit 1000 --json tagName --jq '.[].tagName')"
while read -r tag; do
  other="${tag#v}"
  if [[ "$other" == "$version" || ! "$other" =~ $semver ]]; then
    continue
  fi
  if ! newer "$version" "$other"; then
    echo "release-version.sh: $version is not newer than release $tag" >&2
    exit 1
  fi
done <<<"$tags"
