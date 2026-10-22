// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { renderMarkdown, throttleLatest } from "./markdown-renderer";

describe("renderMarkdown", () => {
  it("keeps allowed formatting", () => {
    const html = renderMarkdown("**bold** *em* `code`\n\n- a\n- b\n\n> quote");
    expect(html).toContain("<strong>bold</strong>");
    expect(html).toContain("<em>em</em>");
    expect(html).toContain("<code>code</code>");
    expect(html).toContain("<li>a</li>");
    expect(html).toContain("<blockquote>");
  });

  it("strips script, images, forms and event handlers", () => {
    const html = renderMarkdown(
      '<img src=x onerror="alert(1)"><form action="https://evil"><input></form><script>alert(2)</script><b onclick="x()">hi</b>',
    );
    expect(html).not.toMatch(/<img|onerror|<form|<input|<script|alert|onclick/i);
    expect(html).toContain("hi");
  });

  it("strips style attributes and style tags", () => {
    const html = renderMarkdown('<p style="position:fixed">x</p><style>body{}</style>');
    expect(html).not.toMatch(/style/i);
    expect(html).toContain("x");
  });

  it("keeps only http(s) links", () => {
    expect(renderMarkdown("[ok](https://example.com)")).toContain('href="https://example.com"');
    for (const bad of ["javascript:alert(1)", "data:text/html,x", "file:///C:/x", "vbscript:x"]) {
      const html = renderMarkdown(`[bad](${bad})`);
      expect(html).not.toContain("href");
      expect(html).toContain("bad");
    }
  });

  it("drops attributes other than href", () => {
    const html = renderMarkdown('<a href="https://x.y" target="_blank" title="t" id="i">l</a>');
    expect(html).toBe('<p><a href="https://x.y">l</a></p>\n');
  });
});

describe("throttleLatest", () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it("renders the latest value once per interval", () => {
    vi.useFakeTimers();
    const render = vi.fn();
    const throttle = throttleLatest(render, 60);
    throttle.schedule("a");
    throttle.schedule("ab");
    expect(render).not.toHaveBeenCalled();
    vi.advanceTimersByTime(60);
    expect(render).toHaveBeenCalledExactlyOnceWith("ab");
    throttle.schedule("abc");
    throttle.flush();
    expect(render).toHaveBeenLastCalledWith("abc");
    throttle.schedule("x");
    throttle.cancel();
    vi.advanceTimersByTime(100);
    expect(render).toHaveBeenCalledTimes(2);
  });
});
