import { readFile } from 'node:fs/promises';
import { pathToFileURL } from 'node:url';

const [editlyModulePath, specPath] = process.argv.slice(2);
if (!editlyModulePath || !specPath) {
  throw new Error('usage: run-editly-spec.mjs <editly-module> <spec.json>');
}

const { default: Editly } = await import(pathToFileURL(editlyModulePath));
const spec = JSON.parse(await readFile(specPath, 'utf8'));
await Editly(spec);
