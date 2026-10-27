import { describe, expect, it } from "vitest";
import { isLocalUrl, urlOrigin } from "./provider-url";

describe("provider endpoint URL", () => {
  it("knows local servers", () => {
    expect(isLocalUrl("http://localhost:11434/v1/chat/completions")).toBe(true);
    expect(isLocalUrl("http://127.0.0.1:1234/v1/chat/completions")).toBe(true);
    expect(isLocalUrl("http://[::1]:8080")).toBe(true);
    expect(isLocalUrl("https://api.example.com/v1/chat/completions")).toBe(false);
    expect(isLocalUrl("not a url")).toBe(false);
  });

  it("compares origins, not paths or queries", () => {
    expect(urlOrigin(" https://API.example.com/v1/messages?x=1 ")).toBe("https://api.example.com");
    expect(urlOrigin("https://api.example.com/other")).toBe(urlOrigin("https://api.example.com/v1/messages"));
    expect(urlOrigin("nope")).toBe("");
  });
});
