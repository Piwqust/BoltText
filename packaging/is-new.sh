#!/bin/bash
# Whether the version in Cargo.toml is one that nobody has yet: "true", or "false" if its tag is there. For GitHub's computers
# (GH_TOKEN, GITHUB_REPOSITORY).
set -euo pipefail
version=$(sed -n 's/^version *= *"\([^"]*\)".*/\1/p' "$(dirname "$0")/../Cargo.toml" | head -1)
# An answer that is neither yes nor no is no answer: then nothing is said, and the run stops.
for try in 1 2 3; do
    code=$(curl -s -o /dev/null -w '%{http_code}' -H "Authorization: Bearer $GH_TOKEN" \
        "${GITHUB_API_URL:-https://api.github.com}/repos/$GITHUB_REPOSITORY/git/ref/tags/v$version" || true)
    case $code in 200) echo false; exit ;; 404) echo true; exit ;; esac
    sleep $((try * 5))
done
echo "GitHub does not say whether v$version is there: $code" >&2
exit 1
