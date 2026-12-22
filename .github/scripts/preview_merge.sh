#!/bin/bash
# Copyright 2026 the Runebender Authors
# SPDX-License-Identifier: Apache-2.0 OR MIT

# Merge every open pull request into main, then any extra branches, for a preview build.
# Usage: preview_merge.sh "<extra branches>" "<skipped branches>"
# Needs GH_TOKEN and GITHUB_REPOSITORY. Writes preview-branches.md for the release notes.
set -euo pipefail

extra="${1:-}"
skip=" ${2:-} "

git config user.name "Runebender preview"
git config user.email "preview@users.noreply.github.com"
# The changelog only ever gains entries, so both sides of a conflict are kept.
echo "docs/CHANGELOG.md merge=union" >> .git/info/attributes
# Recorded resolutions for known conflicts between the branches.
git config rerere.enabled true
git config rerere.autoupdate true
mkdir -p .git/rr-cache
cp -R .github/preview/rr-cache/. .git/rr-cache/

branches=()
if [[ "${INCLUDE_OPEN_PRS:-true}" == true ]]; then
    while IFS= read -r ref; do
        [[ -n $ref ]] && branches+=("$ref")
    done < <(gh api "repos/$GITHUB_REPOSITORY/pulls?state=open&base=main&sort=created&direction=asc&per_page=100" \
        --jq ".[] | select(.head.repo.full_name == \"$GITHUB_REPOSITORY\") | .head.ref")
fi
for ref in $extra; do
    branches+=("$ref")
done

{
    echo "Base: \`main\` @ $(git rev-parse --short HEAD)"
    echo
} > preview-branches.md

failed=()
for ref in "${branches[@]}"; do
    if [[ $skip == *" $ref "* ]]; then
        echo "Skipping $ref"
        continue
    fi
    if grep -qF -- "\`$ref\`" preview-branches.md; then
        continue
    fi
    git fetch --no-tags --quiet origin "refs/heads/$ref"
    sha=$(git rev-parse --short FETCH_HEAD)
    echo "::group::Merge $ref ($sha)"
    if git merge --no-edit --quiet FETCH_HEAD; then
        echo "- \`$ref\` @ $sha" >> preview-branches.md
    elif [[ -z $(git diff --name-only --diff-filter=U) ]]; then
        # rerere resolved every conflicting file with a recorded resolution.
        git commit --no-edit --quiet
        echo "- \`$ref\` @ $sha (known conflict resolved)" >> preview-branches.md
    else
        echo "::error::$ref conflicts with the branches merged before it in: $(git diff --name-only --diff-filter=U | tr '\n' ' ')"
        git merge --abort
        failed+=("$ref")
    fi
    echo "::endgroup::"
done

if ((${#failed[@]})); then
    echo
    echo "These branches could not be merged. Resolve the conflict, or rerun with them under 'skip':"
    printf '  %s\n' "${failed[@]}"
    exit 1
fi
cat preview-branches.md
