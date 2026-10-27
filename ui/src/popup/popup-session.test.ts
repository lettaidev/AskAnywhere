import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { CommandView, ModelPick, ProviderStatus, SessionView } from "../lib/ipc";

const sessionView = vi.fn<() => Promise<SessionView>>();
const runCommand = vi.fn<(sessionId: number, commandId: string, model?: ModelPick) => Promise<void>>();
const providerStatus = vi.fn<() => Promise<ProviderStatus>>();
const modelPickSave = vi.fn<(model: ModelPick) => Promise<void>>();
const captureScreenArea = vi.fn<(sessionId: number) => Promise<void>>();
vi.mock("../lib/ipc", () => ({
  sessionView: () => sessionView(),
  runCommand: (sessionId: number, commandId: string, model: ModelPick) =>
    model === null ? runCommand(sessionId, commandId) : runCommand(sessionId, commandId, model),
  providerStatus: () => providerStatus(),
  modelPickSave: (model: ModelPick) => modelPickSave(model),
  captureScreenArea: (sessionId: number) => captureScreenArea(sessionId),
}));

const { PopupSession, SAVE_PICK_AFTER_MS } = await import("./popup-session.svelte");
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

describe("saved model", () => {
  const flash = { providerId: "a", model: "flash" };
  const pro = { providerId: "a", model: "pro" };
  function status(overrides: Partial<ProviderStatus>): ProviderStatus {
    return {
      configured: true,
      name: "A",
      model: "flash",
      choices: [flash, pro].map((c) => ({ ...c, providerName: "A" })),
      savedPick: null,
      readOnly: false,
      ...overrides,
    };
  }

  beforeEach(() => {
    vi.useFakeTimers();
    providerStatus.mockReset();
    modelPickSave.mockReset().mockResolvedValue();
    runCommand.mockReset().mockResolvedValue();
  });
  afterEach(() => vi.useRealTimers());

  it("a shown popup starts on the saved model and sends it, and the next one too", async () => {
    const session = new PopupSession();
    providerStatus.mockResolvedValue(status({ savedPick: pro }));
    await session.loadProvider(true);
    expect(session.pick).toEqual(pro);
    session.capturing(5);
    expect(session.pick).toEqual(pro);
    sessionView.mockResolvedValue(view({ state: "ready" }));
    await session.refresh();
    session.commands = [command("explain")];
    session.runCommand(0);
    expect(runCommand).toHaveBeenCalledWith(5, "explain", pro);
  });

  it("a pick is used and saved once settled; Auto is saved too", async () => {
    const session = new PopupSession();
    providerStatus.mockResolvedValue(status({}));
    await session.loadProvider(true);
    // Arrowing through the list: only the last pick is written.
    session.choosePick(flash);
    session.choosePick(pro);
    vi.advanceTimersByTime(SAVE_PICK_AFTER_MS);
    expect(modelPickSave).toHaveBeenCalledTimes(1);
    expect(modelPickSave).toHaveBeenLastCalledWith(pro);
    session.reset();
    expect(session.pick).toEqual(pro);
    session.choosePick(null);
    vi.advanceTimersByTime(SAVE_PICK_AFTER_MS);
    expect(modelPickSave).toHaveBeenLastCalledWith(null);
    session.reset();
    expect(session.pick).toBeNull();
  });

  it("a late restore does not undo a pick made meanwhile", async () => {
    const session = new PopupSession();
    let answer: (s: ProviderStatus) => void = () => {};
    providerStatus.mockReturnValueOnce(new Promise((resolve) => (answer = resolve)));
    const restoring = session.loadProvider(true);
    session.choosePick(pro);
    answer(status({ savedPick: flash }));
    await restoring;
    expect(session.pick).toEqual(pro);
  });

  it("an older provider status never overwrites a newer one", async () => {
    const session = new PopupSession();
    let answerFirst: (s: ProviderStatus) => void = () => {};
    providerStatus.mockReturnValueOnce(new Promise((resolve) => (answerFirst = resolve)));
    providerStatus.mockResolvedValueOnce(status({ savedPick: pro }));
    const first = session.loadProvider(true);
    await session.loadProvider(true);
    answerFirst(status({ savedPick: null }));
    await first;
    expect(session.pick).toEqual(pro);
  });

  it("read-only settings keep the pick for this popup only", async () => {
    const session = new PopupSession();
    providerStatus.mockResolvedValue(status({ readOnly: true }));
    await session.loadProvider(true);
    session.choosePick(pro);
    vi.advanceTimersByTime(SAVE_PICK_AFTER_MS);
    expect(session.pick).toEqual(pro);
    expect(modelPickSave).not.toHaveBeenCalled();
    session.reset();
    expect(session.pick).toBeNull();
  });

  it("a failed save is logged and keeps the pick", async () => {
    const session = new PopupSession();
    providerStatus.mockResolvedValue(status({}));
    await session.loadProvider(true);
    modelPickSave.mockRejectedValue("notSaved");
    const logged = vi.spyOn(console, "error").mockImplementation(() => {});
    session.choosePick(pro);
    vi.advanceTimersByTime(SAVE_PICK_AFTER_MS);
    await vi.waitFor(() => expect(logged).toHaveBeenCalledWith("model_pick_save failed", "notSaved"));
    expect(session.pick).toEqual(pro);
    logged.mockRestore();
  });

  it("a settings change keeps a listed pick, and replaces a gone one", async () => {
    const session = new PopupSession();
    providerStatus.mockResolvedValue(status({}));
    await session.loadProvider(true);
    session.choosePick(pro);
    providerStatus.mockResolvedValue(status({ savedPick: pro }));
    await session.loadProvider();
    expect(session.pick).toEqual(pro);
    // "pro" was removed: Rust dropped the saved pick as well.
    providerStatus.mockResolvedValue(status({ choices: [{ ...flash, providerName: "A" }] }));
    await session.loadProvider();
    expect(session.pick).toBeNull();
  });
});

describe("capture button", () => {
  beforeEach(() => captureScreenArea.mockReset().mockResolvedValue());

  it("asks Rust for a new screen area, never while locked or streaming", async () => {
    const session = new PopupSession();
    session.capturing(5);
    session.captureScreenArea();
    expect(captureScreenArea).not.toHaveBeenCalled();
    sessionView.mockResolvedValue(view({ state: "streaming" }));
    await session.refresh();
    session.captureScreenArea();
    expect(captureScreenArea).not.toHaveBeenCalled();
    sessionView.mockResolvedValue(view({ state: "ready" }));
    await session.refresh();
    session.captureScreenArea();
    expect(captureScreenArea).toHaveBeenCalledWith(5);
  });

  it("does nothing while pasting, and shows a refusal", async () => {
    const session = new PopupSession();
    session.capturing(5);
    sessionView.mockResolvedValue(view({ state: "applying" }));
    await session.refresh();
    session.captureScreenArea();
    expect(captureScreenArea).not.toHaveBeenCalled();
    sessionView.mockResolvedValue(view({ state: "done" }));
    await session.refresh();
    captureScreenArea.mockImplementationOnce(() => Promise.reject("busy"));
    session.captureScreenArea();
    await vi.waitFor(() => expect(session.notice).not.toBe(""));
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
