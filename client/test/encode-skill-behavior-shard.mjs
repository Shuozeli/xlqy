import { execFile } from 'node:child_process';
import { copyFile, readdir, rm } from 'node:fs/promises';
import { resolve } from 'node:path';
import { promisify } from 'node:util';

const execFileAsync = promisify(execFile);
const root = resolve(process.env.XLQY_SKILL_ENCODE_ROOT ?? '');
if (!process.env.XLQY_SKILL_ENCODE_ROOT) throw new Error('XLQY_SKILL_ENCODE_ROOT is required');
const ffmpeg = process.env.XLQY_FFMPEG_PATH ?? 'ffmpeg';
const directories = (await readdir(root, { withFileTypes: true }))
  .filter((entry) => entry.isDirectory() && /^\d{3}-/.test(entry.name))
  .map((entry) => entry.name)
  .sort((left, right) => Number.parseInt(left, 10) - Number.parseInt(right, 10));

let encoded = 0;
for (const directory of directories) {
  const sampleDir = resolve(root, directory);
  const files = await readdir(sampleDir);
  const frames = files.filter((file) => /^frame-\d{5}\.png$/.test(file)).sort();
  if (frames.length === 0) continue;
  await execFileAsync(ffmpeg, [
    '-hide_banner', '-loglevel', 'error', '-y', '-framerate', '50',
    '-i', resolve(sampleDir, 'frame-%05d.png'),
    '-vf', 'split[s0][s1];[s0]palettegen=max_colors=128[p];[s1][p]paletteuse=dither=bayer',
    resolve(sampleDir, 'animation.gif'),
  ]);
  await copyFile(resolve(sampleDir, frames[0]), resolve(sampleDir, 'animation.frame-001.png'));
  await Promise.all(frames.map((file) => rm(resolve(sampleDir, file))));
  encoded += 1;
  console.log(`${encoded}: ${directory} (${frames.length} frames)`);
}
console.log(`encoded ${encoded} skill animations on ${process.env.HOSTNAME ?? 'render host'}`);
