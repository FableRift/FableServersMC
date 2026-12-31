#!/usr/bin/env bash
# One-time Cloudflare provisioning for Fable Cloud.
# Requires: npx wrangler login (interactive browser login) first.
set -euo pipefail
cd "$(dirname "$0")"

if ! npx wrangler whoami >/dev/null 2>&1; then
  echo "Not logged in to Cloudflare. Run: npx wrangler login"
  exit 1
fi

echo "==> Creating D1 database 'fable-cloud' (if missing)…"
CREATE_OUT="$(npx wrangler d1 create fable-cloud 2>&1 || true)"
echo "$CREATE_OUT"
DB_ID="$(printf '%s\n' "$CREATE_OUT" | grep -oE '[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}' | head -1 || true)"
if [ -z "$DB_ID" ]; then
  DB_ID="$(npx wrangler d1 list --json 2>/dev/null | python3 -c 'import json,sys; print(next((d["uuid"] for d in json.load(sys.stdin) if d["name"]=="fable-cloud"), ""))' 2>/dev/null || true)"
fi
if [ -n "$DB_ID" ]; then
  python3 - "$DB_ID" <<'PY'
import re, sys
from pathlib import Path
p = Path("wrangler.toml")
s = p.read_text()
s = re.sub(r'database_id = "[^"]+"', f'database_id = "{sys.argv[1]}"', s)
p.write_text(s)
print("Updated wrangler.toml with database_id", sys.argv[1])
PY
else
  echo "Could not determine D1 database_id automatically. Edit wrangler.toml manually."
fi

echo "==> Creating R2 bucket 'fable-cloud-blobs' (if missing)…"
npx wrangler r2 bucket create fable-cloud-blobs 2>&1 || true

echo "==> Applying migrations…"
npx wrangler d1 migrations apply fable-cloud --remote

echo "==> Deploying Worker…"
npx wrangler deploy

echo "Done. Copy the printed https://fable-cloud.<subdomain>.workers.dev URL into Fable Servers → Cloud sync."
