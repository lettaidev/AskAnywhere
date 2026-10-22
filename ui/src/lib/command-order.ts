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
