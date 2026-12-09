// Browser acceptance test for Glyph Studio. Development-only dependency.
// Usage: cargo build --release && node tests/studio.spec.mjs
import { chromium } from "playwright";
import { spawn } from "node:child_process";
import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";

const root = path.resolve(new URL("..", import.meta.url).pathname);
const artifactDir = path.join(root, "tests", "artifacts");
await mkdir(artifactDir, { recursive: true });

const binary = process.env.GLYPH_BIN || path.join(root, "target", "release", "glyph");
const child = spawn(binary, [], {
  cwd: root,
  env: { ...process.env, GLYPH_NO_OPEN: "1", GLYPH_PORT: "0" },
  stdio: ["ignore", "pipe", "pipe"],
});

let stderr = "";
child.stderr.on("data", (chunk) => { stderr += chunk.toString(); });

const url = await new Promise((resolve, reject) => {
  const timer = setTimeout(() => reject(new Error(`server did not start: ${stderr}`)), 15000);
  let buffer = "";
  child.stdout.on("data", (chunk) => {
    buffer += chunk.toString();
    const line = buffer.split("\n")[0];
    const match = line.match(/https?:\/\/\S+/);
    if (match) {
      clearTimeout(timer);
      resolve(match[0]);
    }
  });
  child.on("exit", (code) => {
    clearTimeout(timer);
    reject(new Error(`server exited with ${code}: ${stderr}`));
  });
});

const browser = await chromium.launch({ headless: true });
const context = await browser.newContext({ viewport: { width: 1440, height: 1000 }, acceptDownloads: true });
const page = await context.newPage();
const pageErrors = [];
page.on("pageerror", (error) => pageErrors.push(error.message));
page.on("console", (message) => {
  if (message.type() === "error" && !message.text().includes("favicon")) {
    pageErrors.push(message.text());
  }
});

const pixelSignature = () =>
  page.evaluate(() => {
    const canvas = document.getElementById("specimen-canvas");
    const ctx = canvas.getContext("2d");
    const data = ctx.getImageData(0, 0, canvas.width, canvas.height).data;
    let hash = 2166136261;
    for (let index = 0; index < data.length; index += 13) {
      hash ^= data[index];
      hash = Math.imul(hash, 16777619);
    }
    let ink = 0;
    for (let index = 3; index < data.length; index += 4) {
      if (data[index] > 0) ink += 1;
    }
    return { hash: hash >>> 0, ink };
  });

async function waitForShape() {
  await page.waitForFunction(() => {
    const body = document.querySelectorAll("#shaping-table tbody tr").length;
    return body > 0;
  }, { timeout: 15000 });
}

try {
  await page.goto(url, { waitUntil: "domcontentloaded" });
  await page.waitForSelector("#glyph-list .glyph-item", { timeout: 15000 });
  await page.waitForFunction(() => {
    const canvas = document.getElementById("specimen-canvas");
    if (!canvas) return false;
    const ctx = canvas.getContext("2d");
    const data = ctx.getImageData(0, 0, canvas.width, canvas.height).data;
    for (let index = 3; index < data.length; index += 4) {
      if (data[index] > 0) return true;
    }
    return false;
  }, { timeout: 20000 });
  await waitForShape();

  const upm = await page.locator("#metric-upm").inputValue();
  if (upm !== "1000") throw new Error(`metric inspector did not populate (unitsPerEm=${upm})`);
  const initial = await pixelSignature();
  if (initial.ink < 1000) throw new Error(`specimen looks blank (${initial.ink} ink pixels)`);

  // The default glyph is A; select it explicitly and edit its first point.
  await page.locator('#glyph-list .glyph-item[data-name="A"]').click();
  await page.waitForFunction(() => document.getElementById("glyph-title").textContent === "A");
  const beforeEdit = await pixelSignature();
  const x = Number(await page.locator("#point-x").inputValue());
  await page.locator("#point-x").fill(String(x + 24));
  await page.locator("#point-y").fill("14");
  await page.locator("#apply-point").click();
  await page.waitForFunction(() => document.getElementById("save-state").textContent === "saved", { timeout: 10000 });
  await page.waitForFunction(
    (previous) => {
      const canvas = document.getElementById("specimen-canvas");
      const ctx = canvas.getContext("2d");
      const data = ctx.getImageData(0, 0, canvas.width, canvas.height).data;
      let hash = 2166136261;
      for (let index = 0; index < data.length; index += 13) {
        hash ^= data[index];
        hash = Math.imul(hash, 16777619);
      }
      return (hash >>> 0) !== previous;
    },
    beforeEdit.hash,
    { timeout: 10000 },
  );
  const afterEdit = await pixelSignature();
  await page.screenshot({ path: path.join(artifactDir, "studio-editor.png"), fullPage: false });

  // Undo restores the pre-edit outline; redo reinstates the edit.
  await page.locator("#undo").click();
  await page.waitForFunction(
    (previous) => {
      const canvas = document.getElementById("specimen-canvas");
      const ctx = canvas.getContext("2d");
      const data = ctx.getImageData(0, 0, canvas.width, canvas.height).data;
      let hash = 2166136261;
      for (let index = 0; index < data.length; index += 13) {
        hash ^= data[index];
        hash = Math.imul(hash, 16777619);
      }
      return (hash >>> 0) === previous;
    },
    beforeEdit.hash,
    { timeout: 10000 },
  );
  await page.locator("#redo").click();
  await page.waitForFunction(
    (previous) => {
      const canvas = document.getElementById("specimen-canvas");
      const ctx = canvas.getContext("2d");
      const data = ctx.getImageData(0, 0, canvas.width, canvas.height).data;
      let hash = 2166136261;
      for (let index = 0; index < data.length; index += 13) {
        hash ^= data[index];
        hash = Math.imul(hash, 16777619);
      }
      return (hash >>> 0) === previous;
    },
    afterEdit.hash,
    { timeout: 10000 },
  );

  // Variable-axis slider updates the shaped specimen.
  const slider = page.locator("#axis-list input[type=range]").first();
  const beforeAxis = await pixelSignature();
  await slider.evaluate((element) => {
    element.value = String(Math.round((Number(element.min) + Number(element.max)) * 0.75));
    element.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await page.waitForFunction(
    (previous) => {
      const canvas = document.getElementById("specimen-canvas");
      const ctx = canvas.getContext("2d");
      const data = ctx.getImageData(0, 0, canvas.width, canvas.height).data;
      let hash = 2166136261;
      for (let index = 0; index < data.length; index += 13) {
        hash ^= data[index];
        hash = Math.imul(hash, 16777619);
      }
      return (hash >>> 0) !== previous;
    },
    beforeAxis.hash,
    { timeout: 10000 },
  );

  // Shaping inspector reflects ligatures and marks.
  await page.locator("#specimen-text").fill("fi fl AV To e\u0301");
  await page.waitForFunction(() => {
    const rows = document.querySelectorAll("#shaping-table tbody tr").length;
    return rows >= 8;
  }, { timeout: 10000 });
  const summary = await page.locator("#shaping-summary").innerText();
  if (!summary.includes("glyphs")) throw new Error(`unexpected summary: ${summary}`);

  // Toggle an alternate feature through the UI.
  const salt = page.locator('.feature-chip input[data-feature="salt"]');
  await salt.check();
  await page.waitForTimeout(350);

  // Export through the real download path.
  const downloadPromise = page.waitForEvent("download", { timeout: 15000 });
  await page.locator("#export-font").click();
  const download = await downloadPromise;
  if (download.suggestedFilename() !== "GlyphSans.ttf") {
    throw new Error(`unexpected download name ${download.suggestedFilename()}`);
  }
  const downloadPath = path.join(artifactDir, "GlyphSans.ttf");
  await download.saveAs(downloadPath);

  // Add a new glyph from the UI.
  await page.locator("#new-glyph-open").click();
  await page.locator("#new-glyph-char").fill("Ж");
  await page.locator("#new-glyph-form button[type=submit]").click();
  await page.waitForFunction(() => document.getElementById("glyph-title").textContent.includes("uni04"));
  await page.screenshot({ path: path.join(artifactDir, "studio-last.png"), fullPage: false });

  if (pageErrors.length > 0) {
    throw new Error(`browser errors: ${pageErrors.join(" | ")}`);
  }
  await writeFile(
    path.join(artifactDir, "playwright-result.json"),
    JSON.stringify({ url, initial, afterEdit, summary, download: downloadPath, errors: pageErrors }, null, 2),
  );
  console.log(`PASS studio flow (${initial.ink} ink pixels, inspector: ${summary})`);
} catch (error) {
  await page.screenshot({ path: path.join(artifactDir, "failure.png"), fullPage: false }).catch(() => {});
  console.error("FAIL studio flow:", error.message);
  if (pageErrors.length) console.error("browser errors:", pageErrors);
  process.exitCode = 1;
} finally {
  await browser.close().catch(() => {});
  child.kill("SIGTERM");
}
