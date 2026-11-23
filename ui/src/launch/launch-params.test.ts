import { describe, expect, it } from "vitest";
import { parseLaunchParams } from "./launch-params";

describe("parseLaunchParams", () => {
  it("reads language, theme and the encoded hotkey", () => {
    expect(parseLaunchParams("#lang=vi&theme=dark&hotkey=Ctrl%2BAlt%2BSpace")).toEqual({
      language: "vi",
      theme: "dark",
      hotkey: "Ctrl+Alt+Space",
    });
  });

  it("accepts a fragment without the leading #", () => {
    expect(parseLaunchParams("lang=en&theme=light").language).toBe("en");
  });

  it("falls back to system and no hotkey when parameters are missing", () => {
    expect(parseLaunchParams("")).toEqual({ language: "system", theme: "system", hotkey: null });
  });

  it("ignores unknown values and an empty hotkey", () => {
    expect(parseLaunchParams("#lang=fr&theme=blue&hotkey=%20")).toEqual({
      language: "system",
      theme: "system",
      hotkey: null,
    });
  });
});
