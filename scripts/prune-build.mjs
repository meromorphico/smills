import fs from "node:fs";
import path from "node:path";

const buildDir = path.resolve("build");
if (!fs.existsSync(buildDir)) {
  process.exit(0);
}

const allFiles = [];
function walk(dir) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) walk(full);
    else allFiles.push(full);
  }
}
walk(buildDir);

for (const file of allFiles) {
  const base = path.basename(file);
  if (/^ort-wasm.*\.(wasm|mjs)$/i.test(base) || base === "smills.png") {
    fs.rmSync(file, { force: true });
    continue;
  }
  if (/\.(ttf|woff)$/i.test(base)) {
    const woff2Sibling = file.replace(/\.(ttf|woff)$/i, ".woff2");
    if (fs.existsSync(woff2Sibling) || /^KaTeX_|^nunito/i.test(base)) {
      fs.rmSync(file, { force: true });
    }
  }
}

const ortDir = path.join(buildDir, "ort");
if (fs.existsSync(ortDir)) {
  fs.rmSync(ortDir, { recursive: true, force: true });
}
