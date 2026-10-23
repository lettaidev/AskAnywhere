import { beforeEach, describe, expect, it, vi } from "vitest";
import type { SessionView } from "../lib/ipc";

const sessionView = vi.fn<() => Promise<SessionView>>();
vi.mock("../lib/ipc", () => ({ sessionView: () => sessionView() }));

const { PopupSession } = await import("./popup-session.svelte");

function view(overrides: Partial<SessionView>): SessionView {
  return {
    sessionId: 5,
    state: "done",
    capture: "selected",
    captureDetail: "uia",
    selection: "x",
    truncated: false,
    inputLimit: 20000,
    locked: false,
    pasteAllowed: true,
    interacted: false,
    replaceBlocked: null,
    insertBlocked: null,
    pinned: [],
    run: 1,
    answer: "",
    error: null,
    defaultAction: "replace",
    ...overrides,
  };
}

describe("PopupSession", () => {
  beforeEach(() => sessionView.mockReset());

  it("appends pieces of the current run and drops other sessions", () => {
    const session = new PopupSession();
    session.capturing(5);
    session.chunk(5, 1, "Xin ");
    session.chunk(4, 1, "old session");
    session.chunk(5, 1, "chào");
    expect(session.answer).toBe("Xin chào");
    expect(session.state).toBe("streaming");
  });

  it("drops a late piece of a run that already ended", async () => {
    const session = new PopupSession();
    session.capturing(5);
    session.chunk(5, 1, "part");
    sessionView.mockResolvedValue(view({ state: "stopped", answer: "part" }));
    await session.refresh();
    session.chunk(5, 1, "part"); // delivered after the stop snapshot
    expect(session.answer).toBe("part");
    expect(session.state).toBe("stopped");
    session.chunk(5, 2, "new"); // regenerate
    expect(session.answer).toBe("new");
    expect(session.state).toBe("streaming");
  });

  it("an older refresh response never overwrites a newer one", async () => {
    const session = new PopupSession();
    session.capturing(5);
    let resolveFirst: (v: SessionView) => void = () => {};
    sessionView.mockReturnValueOnce(new Promise((resolve) => (resolveFirst = resolve)));
    sessionView.mockResolvedValueOnce(view({ state: "done", answer: "final" }));
    const first = session.refresh();
    await session.refresh();
    resolveFirst(view({ state: "streaming", answer: "fin" }));
    await first;
    expect(session.state).toBe("done");
    expect(session.answer).toBe("final");
  });

  it("shows thinking until the first piece, only for the current run", async () => {
    const session = new PopupSession();
    session.capturing(5);
    session.thinkingStarted(4, 1); // other session
    expect(session.thinking).toBe(false);
    session.thinkingStarted(5, 1);
    expect(session.thinking).toBe(true);
    expect(session.state).toBe("streaming");
    session.chunk(5, 1, "Hi");
    expect(session.thinking).toBe(false);
    sessionView.mockResolvedValue(view({ state: "done", answer: "Hi" }));
    await session.refresh();
    session.thinkingStarted(5, 1); // late event of an ended run
    expect(session.thinking).toBe(false);
  });
});
