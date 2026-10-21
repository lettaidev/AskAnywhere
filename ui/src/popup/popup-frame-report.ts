import { popupFramePresented } from "../lib/ipc";

type FrameScheduler = (callback: () => void) => unknown;

/**
 * Reports the first frame painted after show `seq`. Two animation frames: the first runs
 * before the paint that includes the shown state, the second after it has been presented.
 * `onFocusChecked` receives whether the webview actually had keyboard focus at that point
 * (window activation alone does not guarantee it).
 */
export function reportFirstFrame(
  seq: number,
  hasFocus: () => boolean,
  onFocusChecked: (focused: boolean) => void,
  nextFrame: FrameScheduler = requestAnimationFrame,
): void {
  nextFrame(() =>
    nextFrame(() => {
      const focused = hasFocus();
      onFocusChecked(focused);
      popupFramePresented(seq, focused).catch((error: unknown) =>
        console.error("popup_frame_presented failed", error),
      );
    }),
  );
}
