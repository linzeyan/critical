#!/opt/homebrew/bin/bash
# make release VERSION=x.y.z (after make check): set the workspace version, commit, tag, and
# push main and the tag. The tag starts .github/workflows/release.yml, which builds the
# macOS, Windows and Linux downloads and publishes the GitHub release.
#
# Usage: make release VERSION=x.y.z   (asks before pushing; --yes as a second argument skips that)
# Needs: a clean main that is not behind origin/main.
set -u
cd "$(dirname "$0")/.."

VERSION=${1:?usage: scripts/release.sh x.y.z [--yes]}
TAG="v$VERSION"
fail() { echo "release: $*" >&2; exit 1; }

[[ $VERSION =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "$VERSION is not x.y.z"
[[ $(git branch --show-current) == main ]] || fail "not on main"
[[ -z $(git status --porcelain) ]] || fail "the working tree has changes"
git fetch --quiet origin || fail "git fetch"
git merge-base --is-ancestor origin/main HEAD || fail "main is behind origin/main"
if git rev-parse --verify --quiet "refs/tags/$TAG" >/dev/null || [[ -n $(git ls-remote --tags origin "refs/tags/$TAG") ]]; then
  fail "$TAG already exists"
fi

current=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"$/\1/p' Cargo.toml)
if [[ $current != "$VERSION" ]]; then
  sed -i '' "/^\[workspace.package\]/,/^\[/s/^version = \".*\"$/version = \"$VERSION\"/" Cargo.toml || fail "sed Cargo.toml"
  cargo update --workspace --offline --quiet || fail "cargo update --workspace"
fi

if [[ $current != "$VERSION" ]]; then
  git add Cargo.toml Cargo.lock || fail "git add"
  git commit --quiet -m "Release $TAG" || fail "git commit"
fi
[[ -z $(git status --porcelain) ]] || fail "uncommitted changes after the release commit"
git show HEAD:Cargo.toml | rg -q -x "version = \"$VERSION\"" || fail "HEAD's Cargo.toml is not $VERSION"
git show HEAD:Cargo.lock | rg -A1 -x 'name = "critical"' | rg -q -x "version = \"$VERSION\"" ||
  fail "HEAD's Cargo.lock is not $VERSION"

git tag -a "$TAG" -m "$TAG" || fail "git tag"
git log --oneline -1
if [[ ${2:-} != --yes ]]; then
  read -r -p "Push main and $TAG to origin? [y/N] " answer
  [[ $answer == [yY] ]] || { echo "Not pushed. Undo with: git tag -d $TAG"; exit 1; }
fi
git push origin main || fail "git push origin main"
# Alone: GitHub sends no tag event when more than three tags arrive in one push.
git push origin "refs/tags/$TAG" || fail "git push $TAG"
echo "Building: https://github.com/linzeyan/critical/actions/workflows/release.yml"
