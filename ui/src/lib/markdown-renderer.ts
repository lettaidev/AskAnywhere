import DOMPurify, { type Config } from "dompurify";
import { Marked } from "marked";

// AI answers are untrusted: Markdown → HTML, then a strict allowlist. No images, forms,
// styles, event handlers or non-http(s) links survive; links are opened only through an
// explicit, confirmed click (see response-view), never by navigating the popup.

const marked = new Marked({ gfm: true, breaks: true, async: false });

const SANITIZE: Config = {
  ALLOWED_TAGS: [
    "p",
    "br",
    "strong",
    "em",
    "code",
    "pre",
    "ul",
    "ol",
    "li",
    "blockquote",
    "h1",
    "h2",
    "h3",
    "h4",
    "a",
  ],
  ALLOWED_ATTR: ["href"],
  FORBID_ATTR: ["style"],
  ALLOW_DATA_ATTR: false,
  ALLOWED_URI_REGEXP: /^https?:\/\//i,
};

export function renderMarkdown(markdown: string): string {
  const html = marked.parse(markdown) as string;
  return DOMPurify.sanitize(html, SANITIZE) as string;
}

/**
 * Calls `render` with the latest value at most every `ms` milliseconds (one render
 * throttle for streaming answers). `flush` renders the pending value now.
 */
export function throttleLatest<T>(render: (value: T) => void, ms: number) {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let pending: { value: T } | undefined;
  const flush = () => {
    if (timer !== undefined) clearTimeout(timer);
    timer = undefined;
    if (pending) {
      const { value } = pending;
      pending = undefined;
      render(value);
    }
  };
  return {
    schedule(value: T) {
      pending = { value };
      timer ??= setTimeout(flush, ms);
    },
    flush,
    cancel() {
      if (timer !== undefined) clearTimeout(timer);
      timer = undefined;
      pending = undefined;
    },
  };
}
