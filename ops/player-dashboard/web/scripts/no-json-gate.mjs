// Build gate (AGENTS.md "No JSON serving"): the dashboard page never ships
// JSON files or source maps and never parses network data as JSON; the report
// is FlatBuffers. Fails the build on any violation.
import { readdirSync, readFileSync, statSync } from 'node:fs';
import path from 'node:path';

const root = path.resolve(process.argv[2] ?? 'dist');
const banned = [
  { re: /\.json\(\)/, what: 'Response.json()' },
  { re: /JSON\.parse\s*\(/, what: 'JSON.parse(' },
  { re: /application\/json/, what: 'application/json' },
];
const problems = [];
function walk(dir) {
  for (const name of readdirSync(dir)) {
    const file = path.join(dir, name);
    if (statSync(file).isDirectory()) {
      walk(file);
      continue;
    }
    const rel = path.relative(root, file);
    if (/\.(json|jsonp|map)$/i.test(name) || name.endsWith('.webmanifest')) {
      problems.push(`${rel}: JSON/manifest/sourcemap file in dist`);
      continue;
    }
    if (!/\.(m?js|html|css)$/i.test(name)) continue;
    const text = readFileSync(file, 'utf8');
    for (const { re, what } of banned) if (re.test(text)) problems.push(`${rel}: contains ${what}`);
  }
}
walk(root);
if (problems.length > 0) {
  console.error(`no-JSON gate failed:\n  ${problems.join('\n  ')}`);
  process.exit(1);
}
console.log(`no-JSON gate ok (${path.relative(process.cwd(), root) || '.'})`);
