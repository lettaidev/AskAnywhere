import type { SessionView } from "../lib/ipc";

/** The answer stopped changing (done, failed or stopped by the user). */
export const isFinished = (view: SessionView) => ["done", "failed", "stopped"].includes(view.state);

/** Replace / Insert below / Copy have something to work with. */
export const canApply = (view: SessionView, hasAnswer: boolean) => isFinished(view) && hasAnswer;

/** Commands have something to work on: selected text or a screen area. */
export const hasCommandInput = (view: SessionView | null) => !!view?.selection || !!view?.image;

/** The session is about a screen area: Replace never applies (nothing was selected). */
export const isScreen = (view: SessionView | null) => view?.capture === "screen";
