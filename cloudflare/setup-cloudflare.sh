#!/usr/bin/env bash
# One-time Cloudflare provisioning for Fable Cloud using the Cloudflare CLI (cf).
# Requires: npx cf auth login (interactive login) first.
set -euo pipefail
cd "$(dirname "$0")"

AUTH_JSON="$(npx cf auth whoami 2>/dev/null || true)"
if ! printf '%s' "$AUTH_JSON" | node -e 'let s="";process.stdin.on("data",d=>s+=d).on("end",()=>{try{const j=JSON.parse(s);process.exit(j.authenticated===true?0:1)}catch{process.exit(1)}})'; then
  echo "Not logged in to Cloudflare. Run: npx cf auth login"
  exit 1
fi

echo "==> Creating D1 database 'fable-cloud' (if missing)…"
CREATE_OUT="$(npx cf d1 create --name fable-cloud 2>&1 || true)"
echo "$CREATE_OUT"
DB_ID="$(printf '%s' "$CREATE_OUT" | node scripts/parse-d1-id.mjs fable-cloud 2>/dev/null || true)"
if [ -z "$DB_ID" ]; then
  echo "==> Looking up existing D1 database 'fable-cloud'…"
  LIST_OUT="$(npx cf d1 list --name fable-cloud 2>&1 || true)"
  DB_ID="$(printf '%s' "$LIST_OUT" | node scripts/parse-d1-id.mjs fable-cloud 2>/dev/null || true)"
fi
if printf '%s' "$DB_ID" | grep -Eq '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'; then
  python3 - "$DB_ID" <<'PY'
import re, sys
from pathlib import Path
p = Path("cloudflare.config.ts")
s = p.read_text()
new = re.sub(r'(bindings\.d1\(\{[\s\S]*?\bid:\s*")[^"]+(")', lambda m: m.group(1) + sys.argv[1] + m.group(2), s, count=1)
if new == s and sys.argv[1] not in s:
    raise SystemExit("Could not update the D1 id in cloudflare.config.ts")
p.write_text(new)
print("Updated cloudflare.config.ts with D1 database id", sys.argv[1])
PY
else
  echo "Could not determine the D1 database UUID automatically. Edit cloudflare.config.ts and set worker.env.DB.id manually."
  exit 1
fi

echo "==> Creating R2 bucket 'fable-cloud-blobs' (if missing)…"
npx cf r2 buckets create --name fable-cloud-blobs 2>&1 || true

echo "==> Applying D1 migrations…"
npx cf d1 migrations apply "$(node scripts/d1-id.mjs)" --dir migrations

echo "==> Building and deploying the Worker with cf…"
npx cf deploy

echo "Done. Copy the printed https://fable-cloud.<subdomain>.workers.dev URL into Fable Servers → Cloud sync."
