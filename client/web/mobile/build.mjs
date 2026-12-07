// Bundle src/main.tsx + src/theme.css into dist/xlqy-mobile.js and dist/xlqy-mobile.css.
// Enforces the exact deploy gates required by tools/web_assets/web_deploy_tree.py
// and mobile/scripts/pack-apk.mjs (no JSON.parse(, no application/json, no source maps,
// no external http(s) URLs).
import { build } from "esbuild";
import { mkdirSync, readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const outdir = path.join(here, "dist");
mkdirSync(outdir, { recursive: true });

await build({
  entryPoints: [path.join(here, "src", "main.tsx")],
  bundle: true,
  minify: true,
  format: "iife",
  target: "es2020",
  platform: "browser",
  jsx: "automatic",
  jsxImportSource: "preact",
  legalComments: "none",
  outfile: path.join(outdir, "xlqy-mobile.js"),
  logLevel: "warning",
});

await build({
  entryPoints: [path.join(here, "src", "theme.css")],
  bundle: true,
  minify: true,
  legalComments: "none",
  outfile: path.join(outdir, "xlqy-mobile.css"),
  logLevel: "warning",
});

for (const name of ["xlqy-mobile.js", "xlqy-mobile.css"]) {
  const filePath = path.join(outdir, name);
  const text = readFileSync(filePath, "utf8");
  const banned = [
    ["JSON.parse(", "JSON.parse( (forbidden by web_deploy_tree.py)"],
    ["application/json", "application/json (forbidden by web_deploy_tree.py)"],
    ["sourceMappingURL", "a source map reference"],
    ["/Users/", "a build-machine path"],
  ];
  const problems = banned.filter(([needle]) =>
    text.toLowerCase().includes(needle.toLowerCase()),
  );
  const urls = text.match(/https?:\/\/[^\s"'`<>)]+/g) ?? [];
  const badUrls = urls.filter((u) => !/^http:\/\/www\.w3\.org\//.test(u));
  if (badUrls.length > 0) {
    problems.push(["url", `off-origin URL ${badUrls[0]}`]);
  }
  if (problems.length > 0) {
    console.error(
      `[mobile] ${name} rejected: ${problems.map(([, w]) => w).join(", ")}`,
    );
    process.exit(1);
  }
  console.log(`[mobile] ${name} ${text.length} bytes`);
}
