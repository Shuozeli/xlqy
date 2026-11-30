import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';

const [reportPath, framesRoot, outputRoot, specRoot] = process.argv.slice(2);
if (!reportPath || !framesRoot || !outputRoot || !specRoot) {
  throw new Error('usage: generate-editly-specs.mjs <report.json> <frames-root> <video-output-root> <spec-root>');
}
const report = JSON.parse(await readFile(resolve(reportPath), 'utf8'));
await mkdir(resolve(specRoot), { recursive: true });
for (const result of report.results) {
  let frames = result.frames;
  if (result.id === 'walk-10s') {
    frames = frames.filter((frame, index) => index > 0 && frame.logicalMs < 10_000);
  } else if (result.id === 'cast-skill') {
    frames = frames.filter((frame, index) => index > 0 && frame.logicalMs < 2_000);
  }
  const positiveDeltas = frames
    .slice(1)
    .map((frame, index) => frame.logicalMs - frames[index].logicalMs)
    .filter((delta) => delta > 0)
    .sort((left, right) => left - right);
  const fallbackDuration = positiveDeltas.length === 0
    ? 0.5
    : positiveDeltas[Math.floor(positiveDeltas.length / 2)] / 1_000;
  const fps = positiveDeltas.length === 0
    ? 30
    : Math.max(30, Math.min(100, Math.ceil(1_000 / positiveDeltas[0])));
  const spec = {
    outPath: resolve(outputRoot, `${result.id}.mp4`),
    width: 800,
    height: 600,
    fps,
    defaults: { transition: null },
    clips: frames.map((frame, index) => ({
      duration: index + 1 < frames.length
        ? Math.max((frames[index + 1].logicalMs - frame.logicalMs) / 1_000, 1 / fps)
        : fallbackDuration,
      layers: [{
        type: 'image',
        path: resolve(framesRoot, result.id, frame.file),
        resizeMode: 'cover',
      }],
    })),
  };
  await writeFile(resolve(specRoot, `${result.id}.json`), `${JSON.stringify(spec, null, 2)}\n`);
}
