import { language, messageKey, t } from "../lib/i18n";
import * as ipc from "../lib/ipc";
import type { ApplyAction, CommandView, ProviderStatus, SessionView } from "../lib/ipc";

// Popup state for the open session. Rust is authoritative (`session_view`); streamed pieces
// are appended locally between refreshes. Every event carries the session id and run, so
// events of a closed session or an older request are dropped here too.

const FINISHED = ["done", "failed", "stopped"];

export class PopupSession {
  view = $state<SessionView | null>(null);
  answer = $state("");
  notice = $state("");
  focused = $state(true);
  commands = $state<CommandView[]>([]);
  provider = $state<ProviderStatus | null>(null);
  showSetup = $state(false);
  /** The model is reasoning; no text yet. */
  thinking = $state(false);
  /** Request run whose pieces are being shown. */
  private run = 0;
  /** Latest run known to be over; its late pieces are dropped. */
  private endedRun = 0;
  /** Counts `session_view` requests, so an older response never overwrites a newer one. */
  private refreshes = 0;

  get id(): number {
    return this.view?.sessionId ?? 0;
  }

  get state() {
    return this.view?.state ?? "none";
  }

  get finished(): boolean {
    return FINISHED.includes(this.state);
  }

  commandName(command: CommandView): string {
    return command.name ?? (language === "vi" ? command.nameVi : command.nameEn);
  }

  /** Popup visible, selection being read: forget everything from before. */
  capturing(seq: number) {
    this.reset();
    this.view = {
      sessionId: seq,
      state: "capturing",
      capture: "capturing",
      captureDetail: null,
      selection: null,
      truncated: false,
      inputLimit: 0,
      locked: true,
      pasteAllowed: false,
      interacted: false,
      replaceBlocked: null,
      insertBlocked: null,
      pinned: [],
      run: 0,
      answer: "",
      error: null,
      defaultAction: "copy",
    };
  }

  reset() {
    this.view = null;
    this.answer = "";
    this.notice = "";
    this.run = 0;
    this.endedRun = 0;
    this.showSetup = false;
    this.thinking = false;
  }

  async refresh(): Promise<void> {
    const expected = this.id;
    const request = ++this.refreshes;
    const view = await ipc.sessionView();
    // Responses can arrive out of order: only the latest request for this session counts.
    if (view.sessionId !== expected || request !== this.refreshes) return;
    // Keep locally streamed text: the snapshot may be older than the last pieces.
    if (view.run !== this.run || view.state !== "streaming") this.answer = view.answer;
    if (view.state !== "streaming") {
      this.endedRun = view.run;
      this.thinking = false;
    }
    this.run = view.run;
    this.view = view;
  }

  async loadProvider(): Promise<void> {
    this.provider = await ipc.providerStatus();
  }

  /**
   * A streamed piece. Pieces of an ended run (stopped, done, failed) are dropped: a piece
   * delivered after the snapshot that ended its run is already part of that snapshot.
   */
  chunk(sessionId: number, run: number, text: string) {
    if (sessionId !== this.id || run < this.run || run <= this.endedRun) return;
    this.startRun(run);
    this.thinking = false;
    this.answer += text;
  }

  /** The model of run `run` reasons before answering: "Thinking…" until its first piece. */
  thinkingStarted(sessionId: number, run: number) {
    if (sessionId !== this.id || run < this.run || run <= this.endedRun) return;
    this.startRun(run);
    if (this.answer === "") this.thinking = true;
  }

  /** First event of a newer run: its answer starts empty. */
  private startRun(run: number) {
    if (run <= this.run) return;
    this.run = run;
    this.answer = "";
    this.thinking = false;
    if (this.view) this.view.state = "streaming";
  }

  /** Done / error / apply notice for `sessionId`: sync with Rust. */
  changed(sessionId: number, notice?: string) {
    if (sessionId !== this.id) return;
    if (notice) this.notice = t(messageKey(`notice.${notice}`, "notice.refusedUnsafe"));
    void this.refresh();
  }

  runCommand(index: number) {
    const command = this.commands[index];
    if (!command || !this.view?.selection || this.view.locked) return;
    this.call(ipc.runCommand(this.id, command.id));
  }

  /**
   * Enter in the prompt: a new prompt, or a follow-up on a finished answer. Resolves true
   * once the request started (the typed text can be cleared then).
   */
  send(text: string): Promise<boolean> {
    if (this.state === "ready") return this.call(ipc.sendPrompt(this.id, text));
    if (this.finished) return this.call(ipc.followUp(this.id, text));
    return Promise.resolve(false);
  }

  regenerate() {
    this.call(ipc.regenerate(this.id));
  }

  stop() {
    this.call(ipc.stop(this.id));
  }

  apply(action: ApplyAction) {
    this.call(ipc.apply(this.id, action));
  }

  /** The clipboard-history question: allow copying, or never copy (UI Automation only). */
  answerConsent(uiaOnly: boolean) {
    this.call(ipc.clipboardConsent(this.id, uiaOnly));
  }

  close() {
    void ipc.closePopup(this.id).catch((error: unknown) => console.error("close failed", error));
  }

  /** Runs a command call; a refusal (Rust sends a code) becomes a translated notice. */
  private call(started: Promise<void>): Promise<boolean> {
    this.notice = "";
    return started.then(
      () => {
        void this.refresh();
        return true;
      },
      (code: unknown) => {
        this.notice = t(messageKey(`refused.${String(code)}`, "refused.other"));
        return false;
      },
    );
  }
}
