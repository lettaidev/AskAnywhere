import { describe, expect, it } from "vitest";
import { PRESETS, endpointPreview, isLocalUrl } from "./provider-presets";

describe("provider presets", () => {
  it("shows where requests go for each format", () => {
    expect(endpointPreview("openai", "https://api.openai.com/v1/")).toBe(
      "https://api.openai.com/v1/chat/completions",
    );
    expect(endpointPreview("anthropic", "https://api.anthropic.com")).toBe(
      "https://api.anthropic.com/v1/messages",
    );
    expect(endpointPreview("anthropic", "https://api.anthropic.com/v1")).toBe(
      "https://api.anthropic.com/v1/messages",
    );
    expect(endpointPreview("anthropic", "https://api.deepseek.com/anthropic")).toBe(
      "https://api.deepseek.com/anthropic/v1/messages",
    );
    expect(endpointPreview("openai", "  ")).toBe("");
  });

  it("knows local servers", () => {
    expect(isLocalUrl("http://localhost:11434/v1")).toBe(true);
    expect(isLocalUrl("http://127.0.0.1:1234/v1")).toBe(true);
    expect(isLocalUrl("http://[::1]:8080")).toBe(true);
    expect(isLocalUrl("https://api.deepseek.com")).toBe(false);
    expect(isLocalUrl("not a url")).toBe(false);
  });

  it("has unique ids and local presets that need no key", () => {
    expect(new Set(PRESETS.map((p) => p.id)).size).toBe(PRESETS.length);
    for (const preset of PRESETS.filter((p) => p.baseUrl && isLocalUrl(p.baseUrl))) {
      expect(preset.needsKey).toBe(false);
    }
  });
});
