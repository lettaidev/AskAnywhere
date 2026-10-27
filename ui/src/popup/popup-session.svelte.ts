import { language, messageKey, t } from "../lib/i18n";
import * as ipc from "../lib/ipc";
import type { ApplyAction, CommandView, ModelPick, ProviderStatus, SessionView } from "../lib/ipc";
import { hasCommandInput } from "./result-state";

// Popup state for the open session. Rust is authoritative (`session_view`); streamed pieces
// are appended locally between refreshes. Every event carries the session id and run, so
// events of a closed session or an older request are dropped here too.

const FINISHED = ["done", "failed", "stopped"];
/** Arrow keys on the model picker change the pick at each step; only the last is saved. */
export const SAVE_PICK_AFTER_MS = 400;

export class PopupSession {
  view = $state<SessionView | null>(null);
  answer = $state("");
  notice = $state("");
  focused = $state(true);
  commands = $state<CommandView[]>([]);
  provider = $state<ProviderStatus | null>(null);
  /** Model picked in the header for this popup's requests (saved for the next); null: Auto. */
  pick = $state<ModelPick>(null);
  showSetup = $state(false);
  /** The model is reasoning; no text yet. */
  thinking = $state(false);
  /** Request run whose pieces are being shown. */
  private run = 0;
  /** Latest run known to be over; its late pieces are dropped. */
  private endedRun = 0;
  /** Counts `session_view` requests, so an older response never overwrites a newer one. */
  private refreshes = 0;
  /** Same for `provider_status`. */
  private providerLoads = 0;
  /** The user picked a model in this popup: a late restore must not undo it. */
  private picked = false;
  /** Pending save of the pick: arrowing through the models saves only the last one. */
  private saveTimer: ReturnType<typeof setTimeout> | undefined;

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
      image: null,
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
    // The next popup starts on the saved model (reloaded from Rust when it is shown).
    this.pick = this.provider?.savedPick ?? null;
    this.picked = false;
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

  /**
   * `restore`: a popup was just shown and starts on the saved model. Also after a settings
   * change: a picked model that is gone goes back to the saved one (Auto when it is gone too).
   */
  async loadProvider(restore = false): Promise<void> {
    const request = ++this.providerLoads;
    const provider = await ipc.providerStatus();
    // Responses can arrive out of order: only the latest one counts.
    if (request !== this.providerLoads) return;
    const pick = this.pick;
    const listed =
      !pick || provider.choices.some((c) => c.providerId === pick.providerId && c.model === pick.model);
    if ((restore && !this.picked) || !listed) this.pick = provider.savedPick;
    this.provider = provider;
  }

  /**
   * A model picked in the header: used for this popup's requests and saved, so the next
   * popups (also after a restart) start on it. A read-only settings file keeps it for this
   * popup only.
   */
  choosePick(pick: ModelPick) {
    this.pick = pick;
    this.picked = true;
    const provider = this.provider;
    if (!provider || provider.readOnly) return;
    provider.savedPick = pick;
    clearTimeout(this.saveTimer);
    this.saveTimer = setTimeout(() => {
      ipc.modelPickSave(pick).catch((e: unknown) => console.error("model_pick_save failed", e));
    }, SAVE_PICK_AFTER_MS);
  }

  /** The header's screen-area button: Rust closes the popup and starts the overlay. */
  captureScreenArea() {
    if (!this.view || this.view.locked || this.state === "streaming" || this.state === "applying") return;
    this.call(ipc.captureScreenArea(this.id));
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
    if (!command || !hasCommandInput(this.view) || this.view?.locked) return;
    this.call(ipc.runCommand(this.id, command.id, this.pick));
  }

  /**
   * Enter in the prompt: a new prompt, or a follow-up on a finished answer. Resolves true
   * once the request started (the typed text can be cleared then).
   */
  send(text: string): Promise<boolean> {
    if (this.state === "ready") return this.call(ipc.sendPrompt(this.id, text, this.pick));
    if (this.finished) return this.call(ipc.followUp(this.id, text, this.pick));
    return Promise.resolve(false);
  }

  regenerate() {
    this.call(ipc.regenerate(this.id, this.pick));
  }

  stop() {
    this.call(ipc.stop(this.id));
  }

  apply(action: ApplyAction) {
    this.call(ipc.apply(this.id, action));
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
