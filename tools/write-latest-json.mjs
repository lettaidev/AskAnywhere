// Writes the updater manifest (`latest.json`) for one release: version, notes, date and the
// signed NSIS installer's download URL + minisign signature (the `.sig` Tauri writes when
// TAURI_SIGNING_PRIVATE_KEY is set). The app checks it at
// https://github.com/<repo>/releases/latest/download/latest.json.
//
// Refuses a signature made with another key than the public key in tauri.conf.json (installed
// apps would reject every later update), and the development staging key unless
// --allow-staging is given (update dry runs).
//
// node tools/write-latest-json.mjs <version> <setup.exe> <out.json> [notes] [repo] [--allow-staging]

import { readFileSync, writeFileSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

/** Key id of the staging updater key (docs/deployment-guide.md). */
const STAGING_KEY_ID = "7AE0945DCFA3400C";

const args = process.argv.slice(2);
const allowStaging = args.includes("--allow-staging");
const [version, setup, out, notes = "", repo = "lettaidev/askanywhere-releases"] = args.filter(
  (a) => a !== "--allow-staging",
);
if (!version || !setup || !out) {
  console.error("usage: write-latest-json.mjs <version> <setup.exe> <out.json> [notes] [repo] [--allow-staging]");
  process.exit(2);
}

/** Minisign key id (hex, as minisign prints it) of a base64-wrapped key or signature file. */
function keyId(wrapped) {
  const lines = Buffer.from(wrapped.trim(), "base64").toString("utf8").split("\n");
  const raw = Buffer.from(lines[1].trim(), "base64");
  return Buffer.from(raw.subarray(2, 10)).reverse().toString("hex").toUpperCase();
}

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const config = JSON.parse(readFileSync(join(root, "src-tauri", "tauri.conf.json"), "utf8"));
const embedded = keyId(config.plugins.updater.pubkey);
const signature = readFileSync(`${setup}.sig`, "utf8").trim();
const signedWith = keyId(signature);
if (signedWith !== embedded) {
  console.error(`installer signed with key ${signedWith}, but the app trusts ${embedded}`);
  process.exit(1);
}
if (embedded === STAGING_KEY_ID && !allowStaging) {
  console.error("the app still embeds the staging updater key; set the production key first");
  process.exit(1);
}

const file = encodeURIComponent(basename(setup));
const manifest = {
  version,
  notes,
  pub_date: new Date().toISOString(),
  platforms: {
    "windows-x86_64": {
      signature,
      url: `https://github.com/${repo}/releases/download/v${version}/${file}`,
    },
  },
};
writeFileSync(out, `${JSON.stringify(manifest, null, 2)}\n`);
console.log(`wrote ${out} for v${version} (key ${embedded})`);
