import { describe, expect, it } from "vitest";
import { altNumbers, moveId } from "./command-order";

describe("moveId", () => {
  it("moves up and down and clamps at the ends", () => {
    const ids = ["a", "b", "c"];
    expect(moveId(ids, 2, 1)).toEqual(["a", "c", "b"]);
    expect(moveId(ids, 0, 2)).toEqual(["b", "c", "a"]);
    expect(moveId(ids, 0, -1)).toBe(ids);
    expect(moveId(ids, 2, 9)).toBe(ids);
  });
});

describe("altNumbers", () => {
  it("numbers only commands that are on, up to nine", () => {
    const list = [true, false, true, ...Array<boolean>(9).fill(true)].map((enabled) => ({ enabled }));
    const numbers = altNumbers(list);
    expect(numbers.slice(0, 3)).toEqual([1, null, 2]);
    expect(numbers[9]).toBe(9);
    expect(numbers[10]).toBeNull();
  });
});
