/// <reference types="vitest/config" />
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

// Tauri injects `app.security.csp` only into assets it serves itself; on desktop the dev
// server is loaded directly, so `devCsp` from tauri.conf.json is sent here as a header.
// Single source of truth: the CSP lives only in tauri.conf.json.
const tauriConf = JSON.parse(
  readFileSync(new URL("../src-tauri/tauri.conf.json", import.meta.url), "utf8"),
) as { app: { security: { devCsp: Record<string, string> } } };
const devCsp = Object.entries(tauriConf.app.security.devCsp)
  .map(([directive, sources]) => `${directive} ${sources}`)
  .join("; ");

// Port must match `build.devUrl` in src-tauri/tauri.conf.json.
export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  server: {
    host: "localhost",
    port: 1420,
    strictPort: true,
    headers: { "Content-Security-Policy": devCsp },
  },
  build: {
    // WebView2 is evergreen Chromium.
    target: "es2022",
    outDir: "dist",
    emptyOutDir: true,
    // Never inline assets as data: URIs; the release CSP (`img-src 'self'`) blocks them.
    assetsInlineLimit: 0,
    // Two pages: the popup (index.html) and the settings window (settings.html).
    rollupOptions: {
      input: {
        popup: fileURLToPath(new URL("index.html", import.meta.url)),
        settings: fileURLToPath(new URL("settings.html", import.meta.url)),
      },
    },
  },
  test: {
    include: ["src/**/*.test.ts"],
  },
});
