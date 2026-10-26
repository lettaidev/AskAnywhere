import { beforeEach, describe, expect, it, vi } from "vitest";
import type { CommandView, SessionView } from "../lib/ipc";

const sessionView = vi.fn<() => Promise<SessionView>>();
const runCommand = vi.fn<(sessionId: number, commandId: string) => Promise<void>>();
vi.mock("../lib/ipc", () => ({
  sessionView: () => sessionView(),
  runCommand: (sessionId: number, commandId: string) => runCommand(sessionId, commandId),
}));

const { PopupSession } = await import("./popup-session.svelte");
const { captureStatus } = await import("./capture-status");
const { hasCommandInput, isScreen } = await import("./result-state");

function view(overrides: Partial<SessionView>): SessionView {
  return {
    sessionId: 5,
    state: "done",
    capture: "selected",
    captureDetail: "uia",
    selection: "x",
    image: null,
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
  beforeEach(() => {
    sessionView.mockReset();
    runCommand.mockReset().mockResolvedValue();
  });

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

  it("runs a command on a screen area (no selected text)", async () => {
    const session = new PopupSession();
    session.capturing(5);
    sessionView.mockResolvedValue(screen());
    await session.refresh();
    session.commands = [command("explain")];
    session.runCommand(0);
    expect(runCommand).toHaveBeenCalledWith(5, "explain");
  });

  it("runs no command without a selection or a screen area", async () => {
    const session = new PopupSession();
    session.capturing(5);
    sessionView.mockResolvedValue(view({ state: "ready", capture: "empty", selection: null }));
    await session.refresh();
    session.commands = [command("explain")];
    session.runCommand(0);
    expect(runCommand).not.toHaveBeenCalled();
  });
});

describe("screen area", () => {
  it("counts as input, and only a screen session is one", () => {
    expect(hasCommandInput(screen())).toBe(true);
    expect(hasCommandInput(view({ selection: "x" }))).toBe(true);
    expect(hasCommandInput(view({ capture: "empty", selection: null }))).toBe(false);
    expect(hasCommandInput(null)).toBe(false);
    expect(isScreen(screen())).toBe(true);
    expect(isScreen(view({}))).toBe(false);
  });

  it("has its own capture status", () => {
    expect(captureStatus(screen())).not.toBe("");
    expect(captureStatus(screen())).not.toBe(captureStatus(view({})));
  });
});

function screen(): SessionView {
  return view({
    state: "ready",
    capture: "screen",
    captureDetail: null,
    selection: null,
    image: "data:image/jpeg;base64,AAAA",
    defaultAction: "copy",
    replaceBlocked: "screenArea",
  });
}

function command(id: string): CommandView {
  return { id, emoji: "", icon: "", name: null, nameVi: id, nameEn: id, defaultAction: "view" };
}
