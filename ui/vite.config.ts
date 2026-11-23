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
    // Never inline assets as data: URIs: `data:` in `img-src` is there only for the popup's
    // screen-area thumbnail (made by Rust), not for bundled files.
    assetsInlineLimit: 0,
    // One page per window: popup (index.html), settings, history, first-run guide, launch screen.
    rollupOptions: {
      input: {
        popup: fileURLToPath(new URL("index.html", import.meta.url)),
        settings: fileURLToPath(new URL("settings.html", import.meta.url)),
        history: fileURLToPath(new URL("history.html", import.meta.url)),
        onboarding: fileURLToPath(new URL("onboarding.html", import.meta.url)),
        launch: fileURLToPath(new URL("launch.html", import.meta.url)),
      },
    },
  },
  test: {
    include: ["src/**/*.test.ts"],
  },
});
