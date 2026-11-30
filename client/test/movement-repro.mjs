import { chromium } from "playwright";
import fs from "fs";

const specPath = process.argv[2] || "specs/movement-after-idle.json";
const spec = JSON.parse(fs.readFileSync(specPath, "utf8"));
function withQuery(base, params) {
  const parsed = new URL(base);
  for (const [key, value] of Object.entries(params)) {
    parsed.searchParams.set(key, value);
  }
  return parsed.toString();
}

const baseUrl = process.env.URL || spec.url || "http://100.64.0.43:8895/";
const uniqueSuffix = `${Date.now()}${Math.floor(Math.random() * 10000)}`;
const url = spec.unique_login
  ? withQuery(baseUrl, {
      account: spec.account || `move_repro_${uniqueSuffix}`,
      password: spec.password || "dev",
      char: spec.char || `mv${uniqueSuffix.slice(-8)}`,
    })
  : baseUrl;

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

const browser = await chromium.launch({
  headless: true,
  args: [
    "--no-sandbox",
    "--enable-unsafe-swiftshader",
    "--use-angle=swiftshader",
    "--ignore-gpu-blocklist",
  ],
});
const page = await browser.newPage();
await page.setViewportSize(spec.viewport || { width: 1280, height: 720 });

const consoleLines = [];
page.on("console", (message) => consoleLines.push(message.text()));
page.on("pageerror", (error) => consoleLines.push(`[pageerror] ${error.message}`));

function distance(a, b) {
  return Math.hypot(a.x - b.x, a.y - b.y);
}

function acceptedPoint(movementLogs) {
  const line = movementLogs.find((entry) => entry.includes("accepted=true"));
  const match = line?.match(/move-result: \((\d+),(\d+)\) accepted=true/);
  return match ? [Number(match[1]), Number(match[2])] : null;
}

async function render() {
  return page.evaluate(() => {
    try {
      return JSON.parse(window.xlqy_render());
    } catch (error) {
      return { error: String(error) };
    }
  });
}

async function state() {
  return page.evaluate(() => {
    try {
      return JSON.parse(window.xlqy_state());
    } catch (error) {
      return { error: String(error) };
    }
  });
}

async function sample(label) {
  const r = await render();
  const s = await state();
  return {
    label,
    camera: r.camera ?? null,
    player: r.player ?? null,
    terrain_cells: r.terrain_cells,
    objects: r.objects,
    state_char: s.char
      ? { x: s.char.x, y: s.char.y, map: s.char.map }
      : null,
  };
}

async function waitForWorld(timeoutMs) {
  await page.waitForFunction(
    () => {
      try {
        const r = JSON.parse(window.xlqy_render());
        return Number.isFinite(r.camera?.player_x) && Number.isFinite(r.camera?.player_y);
      } catch {
        return false;
      }
    },
    null,
    { timeout: timeoutMs },
  );
}

function assertOk(condition, message, details) {
  if (!condition) {
    const suffix = details === undefined ? "" : `\n${JSON.stringify(details, null, 2)}`;
    throw new Error(`${message}${suffix}`);
  }
}

const report = {
  spec: specPath,
  url,
  samples: [],
  commands: [],
  console_tail: [],
};

try {
  console.log(`▶ movement repro ${url}  (spec: ${specPath})`);
  const response = await page.goto(url, { waitUntil: "domcontentloaded", timeout: spec.goto_timeout_ms || 20_000 });
  report.http_status = response?.status();

  await waitForWorld(spec.ready_timeout_ms || 30_000);
  if (spec.debug !== false) {
    await page.evaluate(() => window.xlqy_debug?.(true));
  }
  report.ready = await page.evaluate(() => window.xlqy_ready === true).catch(() => false);
  report.samples.push(await sample("ready"));

  for (const step of spec.steps || []) {
    if (step.sleep_ms !== undefined) {
      await sleep(step.sleep_ms);
      if (step.wait_world !== false) {
        await waitForWorld(step.ready_timeout_ms || spec.ready_timeout_ms || 30_000);
      }
      report.samples.push(await sample(step.label || `after ${step.sleep_ms}ms`));
      continue;
    }

    if (step.walk_by) {
      await waitForWorld(step.ready_timeout_ms || spec.ready_timeout_ms || 30_000);
      const before = await sample(step.label ? `${step.label}:before` : "walk_by:before");
      assertOk(before.camera, "walk_by has no camera/world before command", before);
      const dx = Number(step.walk_by.dx || 0);
      const dy = Number(step.walk_by.dy || 0);
      const destination = [
        Math.round(before.camera.player_x + dx),
        Math.round(before.camera.player_y + dy),
      ];
      const logStart = consoleLines.length;
      await page.evaluate(([x, y]) => window.xlqy_cmd(`walk ${x} ${y}`), destination);
      await sleep(step.observe_ms || 1600);
      const after = await sample(step.label ? `${step.label}:after` : "walk_by:after");
      const movementLogs = consoleLines
        .slice(logStart)
        .filter((line) => line.includes("[fbs] move-result:"));
      const command = {
        type: "walk_by",
        dx,
        dy,
        destination,
        acceptedPoint: acceptedPoint(movementLogs),
        before,
        after,
        movementLogs,
        invalidFrames: consoleLines.filter((line) => line.includes("[fbs] invalid s2c:")),
      };
      report.commands.push(command);

      if (step.expect_accepted !== false) {
        assertOk(
          movementLogs.some((line) => line.includes("accepted=true")),
          "walk_by did not receive accepted MoveResult",
          command,
        );
      }
      if (step.expect_moved_min !== undefined) {
        const travelled = distance(
          { x: before.camera.player_x, y: before.camera.player_y },
          { x: after.camera.player_x, y: after.camera.player_y },
        );
        assertOk(travelled >= Number(step.expect_moved_min), `walk_by moved too little: ${travelled}`, command);
      }
      if (step.expect_arrived_within !== undefined) {
        const arrivalTarget = step.expect_arrived_to === "accepted" && command.acceptedPoint
          ? command.acceptedPoint
          : destination;
        const gap = distance(
          { x: after.camera.player_x, y: after.camera.player_y },
          { x: arrivalTarget[0], y: arrivalTarget[1] },
        );
        assertOk(gap <= Number(step.expect_arrived_within), `walk_by did not arrive: gap=${gap}`, command);
      }
      if (step.expect_confirmed_within !== undefined) {
        const confirmedTarget = step.expect_confirmed_to === "accepted" && command.acceptedPoint
          ? command.acceptedPoint
          : destination;
        const confirmed = after.player?.confirmed;
        assertOk(Array.isArray(confirmed), "walk_by has no confirmed player position", command);
        const gap = distance(
          { x: Number(confirmed[0]), y: Number(confirmed[1]) },
          { x: confirmedTarget[0], y: confirmedTarget[1] },
        );
        assertOk(
          gap <= Number(step.expect_confirmed_within),
          `walk_by confirmed cursor is stale: gap=${gap}`,
          command,
        );
      }
      continue;
    }

    throw new Error(`unknown repro step: ${JSON.stringify(step)}`);
  }

  report.console_tail = consoleLines.slice(-(spec.console_tail || 40));
  console.log(JSON.stringify(report, null, 2));
  console.log("✅ movement repro passed");
  await browser.close();
} catch (error) {
  report.console_tail = consoleLines.slice(-(spec.console_tail || 80));
  console.error(JSON.stringify(report, null, 2));
  await browser.close();
  throw error;
}
