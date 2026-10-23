import type { SessionView } from "../lib/ipc";

/** The answer stopped changing (done, failed or stopped by the user). */
export const isFinished = (view: SessionView) => ["done", "failed", "stopped"].includes(view.state);

/** Replace / Insert below / Copy have something to work with. */
export const canApply = (view: SessionView, hasAnswer: boolean) => isFinished(view) && hasAnswer;
