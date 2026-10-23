// Third-party notices for the About tab: license texts of every shipped Rust crate
// (cargo-about, policy in about.toml) and UI package (pnpm, production dependencies),
// grouped by identical text. Writes ui/src/generated/third-party-notices.json (committed;
// the release workflow regenerates it before building).
//
// node tools/third-party-notices.mjs        (needs `cargo install cargo-about --features cli`)

import { execFileSync, execSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const out = join(root, "ui", "src", "generated", "third-party-notices.json");
const options = { encoding: "utf8", maxBuffer: 64 << 20 };

/** license text → { license, packages } */
const groups = new Map();
function add(license, text, pkg) {
  const key = text.replace(/\r\n/g, "\n").trim();
  const group = groups.get(key) ?? { license, text: key, packages: new Set() };
  group.packages.add(pkg);
  groups.set(key, group);
}

// Rust: one entry per license text, with the crates using it.
// Via a file: cargo-about refuses to write to a redirected stdout under PowerShell.
const rustFile = join(mkdtempSync(join(tmpdir(), "notices-")), "rust.json");
execFileSync("cargo", ["about", "generate", "--format", "json", "--locked", "-c", "about.toml", "-o", rustFile], {
  ...options,
  cwd: root,
});
const rust = JSON.parse(readFileSync(rustFile, "utf8"));
for (const license of rust.licenses) {
  for (const user of license.used_by) {
    add(license.id, license.text, `${user.crate.name} ${user.crate.version}`);
  }
}

// UI: production dependencies bundled into the pages.
// A fixed command line: pnpm is a script shim on Windows, so it needs the shell.
const js = JSON.parse(execSync("pnpm licenses list --prod --json", { ...options, cwd: join(root, "ui") }));
for (const [license, packages] of Object.entries(js)) {
  for (const pkg of packages) {
    const dir = pkg.paths[0];
    const file = existsSync(dir) && readdirSync(dir).find((f) => /^(licen[cs]e|copying)(\.|$)/i.test(f));
    const text = file ? readFileSync(join(dir, file), "utf8") : `${license} (no license file in the package)`;
    for (const version of pkg.versions) add(license, text, `${pkg.name} ${version}`);
  }
}

// Copied into the source without a package: Lucide icon shapes (ui/src/lib/icon.svelte).
add("ISC", readFileSync(join(root, "tools", "vendored-licenses", "lucide-LICENSE.txt"), "utf8"), "lucide (icon shapes)");

const notices = [...groups.values()]
  .map((g) => ({ license: g.license, packages: [...g.packages].sort(), text: g.text }))
  .sort((a, b) => a.license.localeCompare(b.license) || a.packages[0].localeCompare(b.packages[0]));
mkdirSync(dirname(out), { recursive: true });
writeFileSync(out, `${JSON.stringify(notices, null, 1)}\n`);
const count = notices.reduce((n, g) => n + g.packages.length, 0);
console.log(`wrote ${notices.length} license texts for ${count} packages to ${out}`);
