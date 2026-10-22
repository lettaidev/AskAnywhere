import { describe, expect, it } from "vitest";
import { dictionaries, messageKey, t } from ".";

describe("i18n", () => {
  it("vi and en have the same keys and no empty strings", () => {
    const keys = (lang: "vi" | "en") => Object.keys(dictionaries[lang]).sort();
    expect(keys("vi")).toEqual(keys("en"));
    for (const lang of ["vi", "en"] as const) {
      for (const [key, text] of Object.entries(dictionaries[lang])) {
        expect(text.trim(), `${lang}:${key}`).not.toBe("");
      }
    }
  });

  it("placeholders match between languages", () => {
    const params = (text: string) => [...text.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();
    for (const [key, text] of Object.entries(dictionaries.en)) {
      const vi = dictionaries.vi[key as keyof typeof dictionaries.vi];
      expect(params(vi), key).toEqual(params(text));
    }
  });

  it("fills params and falls back for unknown codes", () => {
    expect(t("error.http", { status: 500 })).toMatch(/500/);
    expect(messageKey("error.nope", "error.internal")).toBe("error.internal");
    expect(messageKey("error.timeout", "error.internal")).toBe("error.timeout");
  });
});
