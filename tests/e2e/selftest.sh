#!/usr/bin/env bash
# VersionLoom by TheETR (https://github.com/TheETR/VersionLoom). MIT License, see LICENSE.
# Checks what the self-test published, or removes every "selftest-" release and tag again.
#
#   tests/e2e/selftest.sh verify     the fixture's releases look exactly as expected
#   tests/e2e/selftest.sh cleanup    delete the self-test's releases and tags
#
# Needs GH_TOKEN and GITHUB_REPOSITORY (both set in Actions), gh, jq and unzip.
set -euo pipefail

repo="${GITHUB_REPOSITORY:?}"
prefix="selftest-"
name="VersionLoomFixture-0.1.0"
declare -A expected=(
  ["selftest-v0.1.0-mc1.20.4"]='["1.20.4"]'
  ["selftest-v0.1.0-mc1.20.5"]='["1.20.5","1.20.6","1.21","1.21.1"]'
)
latest_tag="selftest-v0.1.0-mc1.20.5"

releases() {
  gh api "repos/$repo/releases?per_page=100" --jq ".[] | select(.tag_name | startswith(\"$prefix\"))"
}

verify() {
  local problems=() work
  work=$(mktemp -d)
  releases | jq -s . > "$work/releases.json"
  local found want
  found=$(jq -c '[.[].tag_name] | sort' "$work/releases.json")
  want=$(printf '%s\n' "${!expected[@]}" | jq -R . | jq -sc 'sort')
  [ "$found" = "$want" ] || problems+=("releases $found, expected $want")

  for tag in "${!expected[@]}"; do
    local release body info versions span files fabric_id meta wanted_meta
    release=$(jq -c --arg t "$tag" '.[] | select(.tag_name == $t)' "$work/releases.json")
    [ -n "$release" ] || continue
    body=$(jq -r '.body' <<<"$release")
    info=$(grep -o '<!-- versionloom {.*} -->' <<<"$body" | sed -e 's/^<!-- versionloom //' -e 's/ -->$//' || true)
    versions=$(jq -c '.game_versions' <<<"${info:-null}" 2>/dev/null || echo null)
    if [ "$versions" != "${expected[$tag]}" ]; then
      problems+=("$tag: Minecraft versions $versions, expected ${expected[$tag]}")
      continue
    fi
    span=$(jq -r 'if length == 1 then .[0] else "\(.[0])-\(.[-1])" end' <<<"$versions")
    files=$(jq -c '[.assets[].name] | sort' <<<"$release")
    want=$(jq -nc --arg a "$name-fabric-mc$span.jar" --arg b "$name-paper-mc$span.jar" '[$a, $b, "SHA256SUMS.txt"] | sort')
    if [ "$files" != "$want" ]; then
      problems+=("$tag: files $files, expected $want")
      continue
    fi
    fabric_id=$(jq -r '.assets[] | select(.name | contains("-fabric-")) | .id' <<<"$release")
    gh api -H 'Accept: application/octet-stream' "repos/$repo/releases/assets/$fabric_id" > "$work/fabric.jar"
    meta=$(unzip -p "$work/fabric.jar" fabric.mod.json | jq -c '.depends.minecraft')
    wanted_meta=$(jq -c 'if length == 1 then .[0] else . end' <<<"$versions")
    [ "$meta" = "$wanted_meta" ] || problems+=("$tag: fabric.mod.json names $meta, expected $wanted_meta")
    echo "OK $tag: \"$(jq -r .name <<<"$release")\" with $(jq -r 'join(", ")' <<<"$files")"
  done

  local latest
  latest=$(gh api "repos/$repo/releases/latest" --jq .tag_name 2>/dev/null) || latest=none
  [ "$latest" = "$latest_tag" ] || problems+=("Latest is $latest, not $latest_tag")
  rm -rf "$work"

  if [ ${#problems[@]} -gt 0 ]; then
    printf 'PROBLEM %s\n' "${problems[@]}"
    exit 1
  fi
  echo "Self-test releases are as expected."
}

cleanup() {
  gh api "repos/$repo/releases?per_page=100" --jq ".[] | select(.tag_name | startswith(\"$prefix\")) | \"\(.id) \(.tag_name)\"" |
    while read -r id tag; do
      gh api -X DELETE "repos/$repo/releases/$id" > /dev/null
      echo "deleted release $tag"
    done
  gh api "repos/$repo/git/matching-refs/tags/$prefix" --jq '.[].ref' |
    while read -r ref; do
      gh api -X DELETE "repos/$repo/git/$ref" > /dev/null
      echo "deleted $ref"
    done
}

case "${1:-}" in
  verify) verify ;;
  cleanup) cleanup ;;
  *) echo "usage: $0 verify|cleanup" >&2; exit 2 ;;
esac
