// Helpers for the endpoint URL the user types in the provider form. The URL is never changed:
// requests go to it as typed, whatever the API format.

/** `http://localhost…` / `127.x` / `[::1]`: a server on this computer (key usually optional). */
export function isLocalUrl(url: string): boolean {
  try {
    const host = new URL(url.trim()).hostname.toLowerCase();
    return host === "localhost" || host.startsWith("127.") || host === "[::1]";
  } catch {
    return false;
  }
}

/** `scheme://host:port` of `url` (what a saved key is bound to), or "" when not a URL. */
export function urlOrigin(url: string): string {
  try {
    return new URL(url.trim()).origin;
  } catch {
    return "";
  }
}
