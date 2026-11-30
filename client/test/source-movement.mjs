import { chromium } from "playwright";

const browser = await chromium.launch({
  headless: true,
  args: ["--no-sandbox", "--enable-unsafe-swiftshader", "--use-angle=swiftshader"],
});

const page = await browser.newPage();
await page.setViewportSize({ width: 1280, height: 720 });
const messages = [];
page.on("console", (message) => messages.push(message.text()));

const readPosition = (target) => target.evaluate(() => {
  try {
    const camera = JSON.parse(window.xlqy_render()).camera;
    return { x: camera?.player_x, y: camera?.player_y };
  } catch {
    return null;
  }
});

const waitForWorld = async (target) => {
  await target.waitForFunction(() => {
    try {
      const camera = JSON.parse(window.xlqy_render()).camera;
      const render = JSON.parse(window.xlqy_render());
      return Number.isFinite(camera?.player_x) && Number.isFinite(camera?.player_y)
        && render.map?.ready === true && Boolean(render.player?.name);
    } catch {
      return false;
    }
  }, null, { timeout: 20_000 });
};

await page.goto(process.env.XLQY_REVIEW_URL ?? "http://localhost:8894/", {
  waitUntil: "domcontentloaded",
});
await waitForWorld(page);
await page.evaluate(() => window.xlqy_debug(true));

const candidates = [
  [256, 0],
  [-256, 0],
  [0, 128],
  [0, -128],
  [256, 128],
  [-256, -128],
];
let acceptedMove = null;
const attempts = [];

for (const [dx, dy] of candidates) {
  const before = await readPosition(page);
  const logStart = messages.length;
  const destination = [Math.round(before.x + dx), Math.round(before.y + dy)];
  await page.evaluate(([x, y]) => window.xlqy_cmd(`walk ${x} ${y}`), destination);
  await page.waitForTimeout(2200);
  const after = await readPosition(page);
  const movementLogs = messages
    .slice(logStart)
    .filter((line) => line.includes("[fbs] move-result:"));
  const accepted = movementLogs.some((line) => line.includes("accepted=true"));
  const rejected = movementLogs.some((line) => line.includes("accepted=false"));
  attempts.push({ before, after, destination, movementLogs });
  if (accepted && !rejected) {
    acceptedMove = { before, after, destination, movementLogs };
    break;
  }
}

if (!acceptedMove) {
  console.error(JSON.stringify({ attempts, console: messages.slice(-30) }, null, 2));
  throw new Error("server did not accept any adjacent source movement checkpoint");
}

const { before, after, destination, movementLogs } = acceptedMove;
const invalidFrames = messages.filter((line) => line.includes("[fbs] invalid s2c:"));
if (invalidFrames.length > 0) {
  throw new Error(`single-format contract violated:\n${invalidFrames.join("\n")}`);
}
const travelled = Math.hypot(after.x - before.x, after.y - before.y);
if (travelled < 24) {
  throw new Error(`accepted movement did not advance the renderer: travelled=${travelled}\n${JSON.stringify({ acceptedMove, attempts, console: messages.slice(-50) }, null, 2)}`);
}
const acceptedLine = movementLogs.findLast((line) => line.includes("accepted=true"));
const acceptedMatch = acceptedLine?.match(/move-result: \((\d+),(\d+)\) accepted=true/);
const acceptedDestination = acceptedMatch
  ? [Number(acceptedMatch[1]), Number(acceptedMatch[2])]
  : destination;
if (Math.hypot(after.x - acceptedDestination[0], after.y - acceptedDestination[1]) > 4) {
  throw new Error(
    `renderer did not finish at accepted destination: actual=(${after.x},${after.y}) destination=(${acceptedDestination})`,
  );
}

console.log("✓ typed Run/Move/Stand reached the authoritative server");
console.log(`✓ accepted checkpoint: ${movementLogs.at(-1)}`);
console.log("✓ no invalid or legacy FlatBuffers frames were received");
console.log(
  `✓ predicted renderer arrived: (${before.x},${before.y}) → (${after.x},${after.y})`,
);

await browser.close();
