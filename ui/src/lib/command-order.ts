// Command list order in the settings window (Alt+↑/↓, drag and drop) and the Alt+N number
// each command gets in the popup: only commands that are on are numbered, first nine only.

/** `ids` with the item at `from` moved to `to` (clamped); the same array if nothing moves. */
export function moveId(ids: string[], from: number, to: number): string[] {
  const target = Math.max(0, Math.min(ids.length - 1, to));
  if (from === target || from < 0 || from >= ids.length) return ids;
  const next = [...ids];
  const moved = next.splice(from, 1)[0];
  if (moved === undefined) return ids;
  next.splice(target, 0, moved);
  return next;
}

/** Alt+N number per command (null: off, or after the ninth command that is on). */
export function altNumbers(commands: { enabled: boolean }[]): (number | null)[] {
  let n = 0;
  return commands.map((command) => {
    if (!command.enabled) return null;
    n += 1;
    return n <= 9 ? n : null;
  });
}

/** A popup row: the command, its place in the global order, whether it is pinned. */
export interface CommandRow<T> {
  command: T;
  index: number;
  pinned: boolean;
}

/**
 * Commands with the pinned ones first (in pin order), then the rest in their order. Each row
 * keeps its global index, so Alt+N means the same command in every app. Pinned ids that are
 * not in `commands` (deleted or off) are skipped.
 */
export function pinnedFirst<T extends { id: string }>(commands: T[], pinned: string[]): CommandRow<T>[] {
  const index = new Map(commands.map((command, i) => [command.id, i]));
  const top = [...new Set(pinned)].flatMap((id) => {
    const i = index.get(id);
    const command = i === undefined ? undefined : commands[i];
    return command && i !== undefined ? [{ command, index: i, pinned: true }] : [];
  });
  const shown = new Set(top.map((row) => row.command.id));
  const rest = commands.flatMap((command, i) =>
    shown.has(command.id) ? [] : [{ command, index: i, pinned: false }],
  );
  return [...top, ...rest];
}
