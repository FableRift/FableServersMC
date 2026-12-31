// Prints the D1 database UUID from cloudflare.config.ts (used by npm scripts
// and setup-cloudflare.sh, since cf d1 commands require the UUID, not a name).
import fs from "node:fs";

const configPath = new URL("../cloudflare.config.ts", import.meta.url);
const text = fs.readFileSync(configPath, "utf8");
const match = text.match(/bindings\.d1\(\{[\s\S]*?\bid:\s*["']([^"']+)["']/);
if (!match) {
  console.error("Could not find the D1 database id in cloudflare.config.ts");
  process.exit(1);
}
process.stdout.write(match[1]);
