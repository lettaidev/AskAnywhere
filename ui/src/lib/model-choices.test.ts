import { describe, expect, it } from "vitest";
import type { ModelChoice } from "./ipc";
import { groupChoices, pickOf, pickValue } from "./model-choices";

const choices: ModelChoice[] = [
  { providerId: "a", providerName: "DeepSeek", model: "chat" },
  { providerId: "a", providerName: "DeepSeek", model: "reasoner" },
  { providerId: "b", providerName: "Ollama", model: "chat" },
];

describe("model choices", () => {
  it("groups models by provider in Settings order", () => {
    expect(groupChoices(choices)).toEqual([
      { providerId: "a", name: "DeepSeek", items: [{ index: 0, model: "chat" }, { index: 1, model: "reasoner" }] },
      { providerId: "b", name: "Ollama", items: [{ index: 2, model: "chat" }] },
    ]);
  });

  it("maps a pick to the select value and back; the same model name of two providers stays apart", () => {
    expect(pickValue(choices, null)).toBe("");
    expect(pickValue(choices, { providerId: "b", model: "chat" })).toBe("2");
    expect(pickValue(choices, { providerId: "b", model: "gone" })).toBe("");
    expect(pickOf(choices, "2")).toEqual({ providerId: "b", model: "chat" });
    expect(pickOf(choices, "")).toBeNull();
    expect(pickOf(choices, "9")).toBeNull();
  });
});
