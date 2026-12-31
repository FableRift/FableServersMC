#!/usr/bin/env bash
# Bump the app version, commit, tag and push to GitHub.
# Pushing the tag triggers .github/workflows/release.yml, which builds signed
# standalone executables for Linux and Windows and publishes latest.json for
# the in-app updater.
#
# Usage: scripts/release.sh <version>      e.g. scripts/release.sh 0.1.1
set -euo pipefail
VERSION="${1:-}"
if [ -z "$VERSION" ]; then
  echo "Usage: scripts/release.sh <version>   (for example 0.1.1)" >&2
  exit 1
fi
if ! printf '%s' "$VERSION" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+([.-][0-9A-Za-z.-]+)?$'; then
  echo "Version must look like 0.1.1 (semver)." >&2
  exit 1
fi
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
if ! git rev-parse --is-inside-work-tree >/dev/null 2>&1; then
  echo "Not a git repository." >&2
  exit 1
fi
if [ -n "$(git status --porcelain)" ]; then
  echo "Working tree is not clean. Commit or stash your changes first." >&2
  exit 1
fi
BRANCH="$(git rev-parse --abbrev-ref HEAD)"
TAG="v$VERSION"
if git rev-parse "$TAG" >/dev/null 2>&1; then
  echo "Tag $TAG already exists." >&2
  exit 1
fi

python3 - "$VERSION" <<'PY'
import json, re, sys
from pathlib import Path
version = sys.argv[1]
p = Path("package.json"); c = json.loads(p.read_text()); c["version"] = version; p.write_text(json.dumps(c, indent=2) + "\n")
p = Path("src-tauri/tauri.conf.json"); c = json.loads(p.read_text()); c["version"] = version; p.write_text(json.dumps(c, indent=2) + "\n")
p = Path("src-tauri/Cargo.toml"); s = p.read_text(); s = re.sub(r'(?m)^version = "[^"]+"', f'version = "{version}"', s, count=1); p.write_text(s)
PY
# keep package-lock.json in sync (best effort, no network needed with --package-lock-only)
npm install --package-lock-only --ignore-scripts --no-audit --no-fund >/dev/null 2>&1 || true
# keep Cargo.lock in sync with the new crate version
cargo check --manifest-path src-tauri/Cargo.toml >/dev/null 2>&1 || true

git add package.json package-lock.json src-tauri/tauri.conf.json src-tauri/Cargo.toml src-tauri/Cargo.lock
git commit -m "Release v$VERSION"
git tag "$TAG"
echo "Pushing $BRANCH and $TAG to GitHub…"
git push origin "$BRANCH"
git push origin "$TAG"
echo
echo "Release $TAG triggered. Track it with: gh run watch"
echo "Installed apps will offer the update once the release job finishes."
