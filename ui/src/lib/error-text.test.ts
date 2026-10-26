import { describe, expect, it } from "vitest";
import { offersSetup } from "./error-text";
import type { ErrorView } from "./ipc";

const error = (code: string): ErrorView => ({ code, status: null, detail: null });

describe("offersSetup", () => {
  it("offers settings for setup errors whatever the models", () => {
    expect(offersSetup(error("invalidKey"), 3)).toBe(true);
    expect(offersSetup(error("timeout"), 1)).toBe(false);
  });

  it("offers settings for a model that can't read images only when it is the only one", () => {
    expect(offersSetup(error("imageNotSupported"), 1)).toBe(true);
    expect(offersSetup(error("imageNotSupported"), 0)).toBe(true);
    // With several models, the picker and Retry keep the screen area.
    expect(offersSetup(error("imageNotSupported"), 2)).toBe(false);
  });
});
