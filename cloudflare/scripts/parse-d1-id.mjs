// Reads JSON output from `cf d1 create` or `cf d1 list` on stdin and prints
// the D1 database UUID. Handles both { result: ... } API envelopes and bare
// result objects/arrays.
let input = "";
for await (const chunk of process.stdin) input += chunk;
const want = process.argv[2];
let data;
try {
  data = JSON.parse(input);
} catch {
  const m = input.match(/"uuid"\s*:\s*"([0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})"/i);
  if (m) {
    process.stdout.write(m[1]);
    process.exit(0);
  }
  process.exit(1);
}
function find(node) {
  if (!node || typeof node !== "object") return null;
  if (Array.isArray(node)) {
    for (const item of node) {
      const hit = find(item);
      if (hit) return hit;
    }
    return null;
  }
  if (typeof node.uuid === "string" && (!want || node.name === want)) return node.uuid;
  for (const value of Object.values(node)) {
    const hit = find(value);
    if (hit) return hit;
  }
  return null;
}
const id = find(data);
if (!id) process.exit(1);
process.stdout.write(id);
