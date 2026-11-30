import { writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';

const [framesDirectory, outputPath, specPath] = process.argv.slice(2);
if (!framesDirectory || !outputPath || !specPath) {
  throw new Error('usage: generate-editly-timeline.mjs <frames-dir> <output.mp4> <spec.json>');
}

const framePath = (milliseconds) => resolve(
  framesDirectory,
  `frame-${String(milliseconds).padStart(5, '0')}ms.png`,
);

const spec = {
  outPath: resolve(outputPath),
  width: 800,
  height: 600,
  fps: 100,
  defaults: { transition: null },
  clips: Array.from({ length: 200 }, (_, index) => ({
    duration: 0.01,
    layers: [{ type: 'image', path: framePath(index * 10), resizeMode: 'cover' }],
  })),
};

await writeFile(resolve(specPath), `${JSON.stringify(spec, null, 2)}\n`);
