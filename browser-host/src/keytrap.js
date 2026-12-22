// A page with keys of its own may keep a hidden box focused to catch them. That box takes no text
// (inputmode=none), yet it reads as a text input: `f` never reached the link hints, and each time
// the page took the focus back the selected text was lost. With such a box:
// - `f` / `F` the page leaves alone, or pressed right after Esc, ask for link hints;
// - the page gets the focus back only once no text is selected. Its keys still arrive.
// Hidden boxes that do take text (web terminals, code editors) are not touched.
(function (R) {
  if (window.__vtrap) return;
  const say = (tag, text) => console.log(R + tag + "\n" + text);
  const trap = e => {
    if (!e || e.tagName !== "INPUT" || e.inputMode !== "none") return false;
    const r = e.getBoundingClientRect();
    return (r.width <= 2 && r.height <= 2) || r.right + scrollX <= 0 || r.bottom + scrollY <= 0 || getComputedStyle(e).opacity === "0";
  };
  const idle = () => { const a = document.activeElement; return !a || a === document.body; };
  const selected = () => { const s = getSelection(); return !!s && !s.isCollapsed && String(s) !== ""; };
  let box = null;     // the trap that last had the focus
  let kept = false;   // the page wanted it back while text was being selected
  let held = false;   // the left button is down: a selection may be starting
  let escaped = false;
  let focus = null;   // the browser's own focus()

  const release = () => {
    if (!kept || held || selected()) return;
    kept = false;
    if (!idle()) return;
    if (box.isConnected) focus.call(box, { preventScroll: true });
    else say("edit", "0");
  };
  // Only pages with a trap get their focus() wrapped.
  const found = e => {
    if (!trap(e)) return;
    box = e;
    kept = false;
    if (focus) return;
    focus = HTMLElement.prototype.focus;
    HTMLElement.prototype.focus = function (...a) {
      if (this !== box || !idle() || !(held || selected())) return focus.apply(this, a);
      if (!kept) { kept = true; say("edit", "1"); }
    };
  };
  document.addEventListener("focusin", e => found(e.target), true);
  found(document.activeElement);

  addEventListener("mousedown", e => { escaped = false; if (e.button === 0) held = true; }, true);
  const up = () => { held = false; setTimeout(release, 0); };
  addEventListener("mouseup", e => { if (e.button === 0) up(); }, true);
  addEventListener("dragend", up, true);
  addEventListener("mousemove", e => { if (held && !(e.buttons & 1)) up(); }, true);
  document.addEventListener("selectionchange", () => { if (kept) setTimeout(release, 0); });

  const trapped = () => trap(document.activeElement) || (kept && idle());
  // Chromium wants no on-screen keyboard: for a trap, or because nothing takes text any more.
  window.__vtrap = () => {
    const a = document.activeElement;
    if (trapped()) say("edit", "1");
    else if (idle() || !(a.isContentEditable || ["INPUT", "TEXTAREA", "IFRAME"].includes(a.tagName))) say("edit", "0");
  };
  const hints = e => (e.key === "f" || e.key === "F") && !e.ctrlKey && !e.altKey && !e.metaKey && !e.repeat && e.isTrusted && trapped();
  addEventListener("keydown", e => {
    if (escaped && hints(e)) {
      e.preventDefault();
      e.stopImmediatePropagation();
      say("unused", e.key);
    }
    escaped = e.key === "Escape";
  }, true);
  addEventListener("keydown", e => {
    if (e.defaultPrevented || !hints(e)) return;
    e.preventDefault();
    say("unused", e.key);
  });
})
