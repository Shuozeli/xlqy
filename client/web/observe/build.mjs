// Bundle src/page.js with the pinned Sentry SDK into dist/xlqy-observe.js
// (one classic script; client/index.html inlines it before loading.js).
// Run by trunk's pre_build hook (build.sh) and by `pnpm run build`.
// Fails closed on anything the web deploy gate would reject in shipped JS.
import { build } from "esbuild";
import { mkdirSync, readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const outfile = path.join(here, "dist", "xlqy-observe.js");
mkdirSync(path.dirname(outfile), { recursive: true });
await build({
  entryPoints: [path.join(here, "src", "page.js")],
  bundle: true,
  minify: true,
  format: "iife",
  target: "es2020",
  platform: "browser",
  legalComments: "eof",
  outfile,
  logLevel: "warning",
});
const text = readFileSync(outfile, "utf8");
const banned = [
  ["</script", "a closing script tag (breaks inlining)"],
  ["JSON.parse(", "JSON.parse( (web_deploy_tree.py verify)"],
  ["application/json", "application/json (web_deploy_tree.py verify)"],
  ["sourceMappingURL", "a source map reference"],
];
const problems = banned.filter(([needle]) => text.toLowerCase().includes(needle.toLowerCase()));
if (problems.length) {
  console.error(`xlqy-observe bundle rejected: ${problems.map(([, what]) => what).join(", ")}`);
  process.exit(1);
}
console.log(`[observe] ${path.relative(process.cwd(), outfile)} ${text.length} bytes`);
