// Feedback button and form. One <script src=".../feedback.js" data-app="my-app"> is all a page needs.
// Sends the words, and a picture of the screen if it is left ticked, to the feedback-intake service.
// Nothing is sent until Send is tapped. With no internet it waits in localStorage. No secrets live here.
(function () {
  if (window.FeedbackIntake) return;
  const SCRIPT = document.currentScript, DATA = (SCRIPT && SCRIPT.dataset) || {};
  const BASE = new URL("./", (SCRIPT && SCRIPT.src) || location.href).href;
  const QUEUE_CHARS = 900000;     // keep the queue small: a full localStorage would stop the page saving its own things
  const MAX_SHOT = 780 * 1024;

  const cfg = {
    app: DATA.app || "",                          // id in the service's apps.json
    endpoint: DATA.endpoint || "/api/feedback",   // must be on the same origin as the page
    version: DATA.version || "",                  // text, or a function (may be async) returning text
    getState: null,                               // function (may be async) returning an object to attach
    beforePicture: null,                          // function (may be async) run right before the picture is taken, see README
    title: null,                                  // text or function; default document.title
    chips: [["bug", "\u{1F41E} Bug"], ["too-hard", "Too hard"], ["too-easy", "Too easy"],
      ["love", "\u2764\uFE0F I love it"], ["idea", "\u{1F4A1} Idea"]],
    storageKey: null,                             // localStorage prefix; default "feedback-intake:<app>:"
    dockBefore: DATA.dockBefore || "",            // selector: sit in the page's header, before this element, until dragged out
    button: DATA.button !== "off",                // false: no button of ours; the page opens the form itself
    allowHide: null,                              // offer to hide the button; default only if the page has [data-feedback-open]
    background: "",                               // colour behind the picture; default the page's own
    texts: {
      title: "Tell us what you think",
      placeholder: "Type here, or just tap one below",
      picture: "Include a picture of the screen",
      notice: "",                                 // shown above Send, such as who will be able to read it
      show: "Show the feedback button",
      hidden: "The button is hidden.",
      cancel: "Cancel", send: "Send", sending: "Sending\u2026", ok: "OK",
      empty: "Please type a few words, or tap one of the buttons above.",
      failed: "Sorry, that did not go. Please try again.",
      sentTitle: "Thank you! Sent.", sentText: "We read every message.",
      queuedTitle: "Thank you!", queuedText: "It could not be sent right now. Your message is saved and will be sent by itself later.",
    },
  };
  function configure(o) {
    for (const [k, v] of Object.entries(o || {})) {
      if (v === undefined || !(k in cfg)) continue;
      if (k === "texts") Object.assign(cfg.texts, v); else cfg[k] = v;
    }
    if (mounted) { place(get("pos") || { side: "right", y: .72 }); hide(); label(); }
  }

  const key = k => (cfg.storageKey || "feedback-intake:" + cfg.app + ":") + k;
  const get = k => { try { return JSON.parse(localStorage.getItem(key(k))); } catch (e) { return null; } };
  const put = (k, v) => { try { localStorage.setItem(key(k), JSON.stringify(v)); return true; } catch (e) { return false; } };
  const wait = ms => new Promise(r => setTimeout(r, ms));
  // A setting that may be a value or a function. A page's own mistake must never stop the feedback.
  const ask = async v => {
    try { return typeof v === "function" ? await Promise.race([v(), wait(3000)]) : v; }
    catch (e) { console.warn("feedback:", e); return null; }
  };

  // ---- Picture of the screen ----
  let lib;
  const loadLib = () => lib = lib || new Promise((ok, no) => {
    const s = document.createElement("script");
    s.src = BASE + "vendor/html2canvas.min.js";
    s.onload = () => ok(window.html2canvas);
    s.onerror = () => { lib = null; s.remove(); no(new Error("html2canvas did not load")); };
    document.head.appendChild(s);
  });

  // html2canvas gets a few things wrong. Put them right in its copy of the page before it draws:
  // - it draws each <svg> without the shared <symbol>s and with the wrong inherited colours, so turn each into a finished <img>
  // - it clips the insides of moved boxes (cards) in the wrong place, so move them with `translate`, which it leaves to the browser
  // - it draws inset shadows as thick frames, so leave those out
  const SVG_PROPS = ["fill", "fill-opacity", "fill-rule", "stroke", "stroke-width", "stroke-opacity", "stroke-linecap",
    "stroke-linejoin", "stroke-dasharray", "stroke-dashoffset", "opacity", "color", "display", "visibility", "transform",
    "transform-origin", "transform-box", "font-family", "font-size", "font-weight", "font-style", "letter-spacing",
    "text-anchor", "dominant-baseline", "clip-path", "mask", "filter", "mix-blend-mode", "paint-order", "stop-color", "stop-opacity"];
  const local = v => v.replace(/url\("?[^")]*#([^")]+)"?\)/g, "url(#$1)");

  async function tidyClone(doc) {
    const win = doc.defaultView, jobs = [], loads = [];
    for (const el of doc.body.querySelectorAll("*")) {
      if (el.namespaceURI === "http://www.w3.org/2000/svg") {
        if (el.tagName !== "svg" || el.parentElement.closest("svg")) continue;
        const cs = win.getComputedStyle(el), w = parseFloat(cs.width), h = parseFloat(cs.height);
        if (cs.visibility === "hidden" || !el.getClientRects().length || !(w > 0 && h > 0)) continue;
        jobs.push([el, drawSvg(el, cs, w, h, win)]);
        continue;
      }
      const cs = win.getComputedStyle(el);
      if (cs.backgroundImage.includes("repeating-")) {        // striped card backs: not supported, so use one plain colour
        const c = /(rgba?\([^)]*\)|#\w+)/.exec(cs.backgroundImage);
        el.style.backgroundImage = "none"; if (c) el.style.backgroundColor = c[1];
      }
      if (cs.boxShadow.includes("inset")) el.style.boxShadow = "none";
      const m = /^matrix\(1, 0, 0, 1, ([^,]+), ([^)]+)\)$/.exec(cs.transform);
      if (m && (!cs.translate || cs.translate === "none")) {
        el.style.transition = "none"; el.style.transform = "none"; el.style.translate = m[1] + "px " + m[2] + "px";
      }
    }
    for (const [el, src] of jobs) {
      const img = doc.createElement("img");
      img.style.cssText = el.style.cssText;        // html2canvas has already written the full computed style here
      img.src = src;
      el.replaceWith(img);
      loads.push(img.decode().catch(() => {}));
    }
    await Promise.all(loads);
  }

  function drawSvg(svg, rootStyle, w, h, win) {
    const out = svg.cloneNode(true), from = [svg, ...svg.querySelectorAll("*")], to = [out, ...out.querySelectorAll("*")];
    from.forEach((el, i) => {
      if (el.closest("symbol,defs")) return;
      const cs = i ? win.getComputedStyle(el) : rootStyle;
      let css = "";
      for (const p of SVG_PROPS) {
        const v = !i && /^(transform|opacity|filter|clip-path|mask|mix-blend|display)/.test(p) ? "" : cs.getPropertyValue(p);
        if (v) css += p + ":" + local(v) + ";";
      }
      to[i].setAttribute("style", css);
    });
    // Bring in shapes kept elsewhere on the page, from the real page because the copy's colours are already baked in.
    const have = new Set(to.map(e => e.id)), defs = svg.ownerDocument.createElementNS("http://www.w3.org/2000/svg", "defs");
    const need = nodes => {
      for (const el of nodes) for (const a of el.attributes) {
        const ids = /href$/.test(a.name) && a.value[0] === "#" ? [a.value.slice(1)] : [...a.value.matchAll(/url\("?#([^")]+)"?\)/g)].map(m => m[1]);
        for (const id of ids) if (!have.has(id)) {
          have.add(id);
          const t = document.getElementById(id);
          if (t) { const c = t.cloneNode(true); defs.append(c); need([c, ...c.querySelectorAll("*")]); }
        }
      }
    };
    need(to);
    out.prepend(defs);
    if (!out.hasAttribute("viewBox")) out.setAttribute("viewBox", "0 0 " + w + " " + h);
    out.setAttribute("width", w * 2); out.setAttribute("height", h * 2);
    return "data:image/svg+xml;charset=utf-8," + encodeURIComponent(new XMLSerializer().serializeToString(out));
  }

  function backdrop() {
    if (cfg.background) return cfg.background;
    for (const el of [document.body, document.documentElement]) {
      const c = getComputedStyle(el).backgroundColor;
      if (c && c !== "transparent" && c !== "rgba(0, 0, 0, 0)") return c;
    }
    return "#ffffff";
  }

  async function shoot() {
    const h2c = await loadLib();
    // A WebGL canvas is empty once its frame is shown. html2canvas copies the canvases before it first waits, so what the
    // page draws in this hook is still there. Only promises may stand between the two: no timers, no new frames.
    const after = await ask(cfg.beforePicture);
    if (after === false) return null;
    try { return await draw(h2c); } finally { if (typeof after === "function") after(); }
  }

  async function draw(h2c) {
    const w = innerWidth, h = innerHeight;
    const c = await h2c(document.documentElement, {
      x: scrollX, y: scrollY, width: w, height: h, windowWidth: w, windowHeight: h,
      scale: Math.min(2, window.devicePixelRatio || 1, 1170 / w), logging: false, backgroundColor: backdrop(),
      ignoreElements: el => el.localName === "noscript" || (el.classList && (el.classList.contains("fbi-btn") || el.classList.contains("fbi-sheet"))),
      onclone: doc => tidyClone(doc).catch(e => console.warn("feedback picture:", e)),
    });
    let q = 0.85, url;
    do { url = c.toDataURL("image/jpeg", q); q -= 0.2; } while (url.length * 0.75 > MAX_SHOT && q > 0.2);
    c.width = c.height = 0;       // give the memory back at once (iOS is strict about canvas memory)
    return /^data:image\/jpeg/.test(url) && url.length * 0.75 <= MAX_SHOT ? url : null;
  }

  // ---- What goes with the words ----
  async function facts() {
    let [version, title, state] = await Promise.all([ask(cfg.version), ask(cfg.title), ask(cfg.getState)]);
    try {
      if (state != null && (typeof state !== "object" || Array.isArray(state))) state = { value: state };
      if (state == null || JSON.stringify(state).length >= 20000) state = null;
    } catch (e) { state = null; }
    return {
      page: location.pathname, title: String(title || document.title || ""), version: String(version || ""),
      viewport: innerWidth + "x" + innerHeight + " @" + (window.devicePixelRatio || 1),
      userAgent: navigator.userAgent, time: new Date().toISOString(),
      standalone: navigator.standalone === true || matchMedia("(display-mode: standalone)").matches,
      state,
    };
  }

  // ---- Sending ----
  // "sent", "bad" (refused for good), "none" (no feedback service here, or not for this page) or "later" (try again).
  async function post(report) {
    const stop = new AbortController(), t = setTimeout(() => stop.abort(), 25000);
    try {
      const r = await fetch(new URL(cfg.endpoint, document.baseURI), { method: "POST", headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ app: cfg.app, ...report }), signal: stop.signal });
      if (r.ok) {         // a server without the service may answer anything with a page of its own
        const answer = await r.json().catch(() => null);
        return answer && answer.ok ? "sent" : "none";
      }
      return r.status === 400 || r.status === 413 ? "bad" : [403, 404, 405, 415, 501].includes(r.status) ? "none" : "later";
    } catch (e) { return "later"; } finally { clearTimeout(t); }
  }
  function queue(report) {
    const q = [...(get("queue") || []), report].slice(-20);
    for (const r of q) if (JSON.stringify(q).length > QUEUE_CHARS) r.image = null;   // oldest pictures go first
    if (put("queue", q)) return true;
    for (const r of q) r.image = null;
    return put("queue", q);
  }
  let flushing = false;
  async function flush() {
    if (flushing || navigator.onLine === false) return;
    flushing = true;
    try {
      for (const r of get("queue") || []) {
        if (!["sent", "bad"].includes(await post(r))) break;          // the server ignores a repeated id, so a double send is harmless
        const left = (get("queue") || []).filter(x => x.id !== r.id);
        if (left.length) put("queue", left); else localStorage.removeItem(key("queue"));
      }
    } finally { flushing = false; }
  }

  // ---- The sheet ----
  let open = false, back = null;      // back: what had the keyboard before
  const giveBack = () => { if (back && back.isConnected && back.focus) back.focus({ preventScroll: true }); };
  async function start() {
    if (open) return;
    open = true; back = document.activeElement;
    btn.classList.add("busy");
    try {
      const info = facts();
      const shot = shoot().catch(e => { console.warn("feedback picture:", e); return null; });
      await Promise.race([shot, wait(6000)]);
      sheet(await info, shot);
    } catch (e) { open = false; throw e; } finally { btn.classList.remove("busy"); }
  }

  const make = (tag, cls, text) => {
    const el = document.createElement(tag);
    if (cls) el.className = cls;
    if (text != null) el.textContent = text;
    if (tag === "button") el.type = "button";
    return el;
  };

  // A box over the page. The page may listen for keys and touches everywhere, so ours stay inside it.
  function overlay(title, onEscape) {
    const o = make("div", "fbi-sheet"), box = make("div", "fbi-box");
    o.tabIndex = -1;        // so that it can take the keyboard from the page, wherever in it is tapped
    box.setAttribute("role", "dialog"); box.setAttribute("aria-modal", "true"); box.setAttribute("aria-label", title);
    box.append(make("h2", "", title)); o.append(box);
    // A box opened as a finger lifts also receives that same tap's click. Ignore clicks until it has had a touch of its own.
    const t = performance.now(); let own = false;
    o.addEventListener("pointerdown", () => { own = true; }, true);
    o.addEventListener("click", e => {
      if (!own && e.detail && performance.now() - t < 500) { e.stopPropagation(); e.preventDefault(); }
    }, true);
    for (const ev of ["keydown", "keyup", "keypress", "pointerdown", "pointermove", "pointerup", "touchstart", "touchmove", "touchend",
      "mousedown", "mouseup", "click", "input", "paste"]) o.addEventListener(ev, e => { if (ev === "keydown" && e.key === "Escape") onEscape(); e.stopPropagation(); });
    return [o, box];
  }

  function thanks(title, text) {
    const close = () => { o.remove(); giveBack(); }, [o, box] = overlay(title, close), b = make("button", "fbi-b fbi-main", cfg.texts.ok);
    b.onclick = close;
    box.append(make("p", "", text), b);
    document.body.appendChild(o);
    b.focus({ preventScroll: true });
  }

  function sheet(info, shot) {
    const T = cfg.texts, vv = window.visualViewport;
    const fit = () => { o.style.height = vv.height + "px"; o.style.top = vv.offsetTop + "px"; };
    const close = () => {
      if (vv) { vv.removeEventListener("resize", fit); vv.removeEventListener("scroll", fit); }
      text.blur(); o.remove(); open = false; giveBack();
    };
    const [o, box] = overlay(T.title, close);
    const text = make("textarea"), chips = make("div", "fbi-chips"), note = make("p", "fbi-note"), go = make("div", "fbi-go");
    const no = make("button", "fbi-b", T.cancel), send = make("button", "fbi-b fbi-main", T.send);
    const check = (cls, words) => {
      const l = make("label", "fbi-check"), i = make("input", cls);
      i.type = "checkbox"; i.checked = true; l.append(i, make("span", "", words));
      return [l, i];
    };
    text.maxLength = 4000; text.placeholder = T.placeholder; text.setAttribute("aria-label", T.title);
    note.setAttribute("role", "status");
    const [picRow, pic] = check("fbi-pic", T.picture), [showRow, show] = check("fbi-show", T.show);
    const trap = make("div", "fbi-hp"), website = make("input");      // only a bot fills this in
    trap.setAttribute("aria-hidden", "true"); website.name = "website"; website.tabIndex = -1; website.autocomplete = "off"; trap.append(website);
    go.append(no, send);
    box.append(text, chips, picRow, trap);
    if (T.notice) box.append(make("p", "fbi-notice", T.notice));
    box.append(note, go);
    if (cfg.button && (cfg.allowHide == null ? document.querySelector("[data-feedback-open]") : cfg.allowHide)) box.append(showRow);

    let chip = "";
    for (const [id, words] of cfg.chips || []) {
      const b = make("button", "fbi-b", words);
      b.setAttribute("aria-pressed", "false");
      b.onclick = () => {
        chip = chip === id ? "" : id; note.textContent = "";
        for (const x of chips.children) x.setAttribute("aria-pressed", String(x === b && !!chip));
      };
      chips.appendChild(b);
    }
    shot.then(url => {
      if (url) { const i = new Image(); i.alt = ""; i.src = url; picRow.appendChild(i); }
      else { pic.checked = false; picRow.style.display = "none"; }
    });
    show.checked = !get("hidden");
    show.onchange = () => { put("hidden", !show.checked); hide(); note.textContent = show.checked ? "" : T.hidden; };

    // Stay inside the part of the screen the keyboard leaves free.
    if (vv) { vv.addEventListener("resize", fit); vv.addEventListener("scroll", fit); fit(); }
    no.onclick = close;
    text.oninput = () => { note.textContent = ""; };
    send.onclick = async () => {
      const words = text.value.trim();
      if (!words && !chip) { note.textContent = T.empty; return; }
      send.disabled = true; send.textContent = T.sending;
      const id = [...crypto.getRandomValues(new Uint8Array(8))].map(b => b.toString(16).padStart(2, "0")).join("");
      const image = pic.checked ? await Promise.race([shot, wait(8000)]) : null;
      const report = { app: cfg.app, id, text: words, chip, website: website.value, image: image || null, ...info };
      const answer = await post(report), sent = answer === "sent";
      if (!sent && !(answer === "later" && queue(report))) { send.disabled = false; send.textContent = T.send; note.textContent = T.failed; return; }
      close();
      thanks(sent ? T.sentTitle : T.queuedTitle, sent ? T.sentText : T.queuedText);
    };
    document.body.appendChild(o);
    o.focus({ preventScroll: true });      // not the text field, which would bring up a phone's keyboard over the form
  }

  // ---- The button ----
  let mounted = false, drag = null, dragged = false;
  const btn = make("button", "fbi-btn");
  const hide = () => { btn.hidden = !cfg.button || !!get("hidden"); };
  const label = () => btn.setAttribute("aria-label", cfg.texts.title);
  btn.innerHTML = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round" aria-hidden="true">' +
    '<path d="M4 4h16a1.5 1.5 0 0 1 1.5 1.5v10A1.5 1.5 0 0 1 20 17h-8l-5 4v-4H4a1.5 1.5 0 0 1-1.5-1.5v-10A1.5 1.5 0 0 1 4 4Z"/>' +
    '<path d="M7.5 10.5h.01M12 10.5h.01M16.5 10.5h.01" stroke-width="2.6" stroke-linecap="round"/></svg>';
  const place = p => {
    btn.classList.toggle("left", p.side === "left");
    btn.style.left = btn.style.top = "";
    btn.style.setProperty("--y", p.y);
  };
  // Until a place has been chosen by hand, rest where the button covers the fewest things to tap.
  function settle() {
    if (get("pos") || open || drag || btn.hidden) return;
    let best = null;
    btn.style.pointerEvents = "none";
    for (const y of [.72, .8, .64, .56, .88, .48, .4, .3, .2]) for (const side of ["right", "left"]) {
      const cx = side === "left" ? 28 : innerWidth - 28, cy = Math.max(106, Math.min(innerHeight - 38, y * innerHeight + 26));
      let score = side === "left" ? .5 : 0;
      for (const [dx, dy] of [[0, 0], [-22, 0], [22, 0], [0, -22], [0, 22]]) {
        const el = document.elementFromPoint(cx + dx, cy + dy);
        if (el && (el.closest("button,a,input,label,canvas,[role=button]") || getComputedStyle(el).cursor === "pointer")) score++;
      }
      if (!best || score < best.score) best = { side, y, score };
    }
    btn.style.pointerEvents = "";
    place(best);
  }

  btn.addEventListener("pointerdown", e => {
    e.stopPropagation(); dragged = false;
    const r = btn.getBoundingClientRect();
    drag = { id: e.pointerId, x: e.clientX, y: e.clientY, dx: e.clientX - r.left, dy: e.clientY - r.top };
    try { btn.setPointerCapture(e.pointerId); } catch (err) {}
  });
  btn.addEventListener("pointermove", e => {
    e.stopPropagation();
    if (!drag || e.pointerId !== drag.id) return;
    if (!dragged && Math.hypot(e.clientX - drag.x, e.clientY - drag.y) < 10) return;   // a shaky tap is still a tap
    dragged = true; btn.classList.add("drag");
    if (btn.classList.contains("docked")) { btn.classList.remove("docked"); document.body.appendChild(btn); }
    btn.style.left = Math.max(0, Math.min(innerWidth - 52, e.clientX - drag.dx)) + "px";
    btn.style.top = Math.max(0, Math.min(innerHeight - 52, e.clientY - drag.dy)) + "px";
  });
  const drop = e => {
    e.stopPropagation();
    if (!drag || e.pointerId !== drag.id) return;
    drag = null; btn.classList.remove("drag");
    if (!dragged) return;
    const p = { side: (parseFloat(btn.style.left) + 26) < innerWidth / 2 ? "left" : "right", y: +(parseFloat(btn.style.top) / innerHeight).toFixed(4) };
    put("pos", p); place(p);
    setTimeout(() => { dragged = false; }, 400);   // swallow the click that ends the drag
  };
  btn.addEventListener("pointerup", drop);
  btn.addEventListener("pointercancel", drop);
  for (const ev of ["touchstart", "touchmove", "touchend", "mousedown", "mouseup"]) btn.addEventListener(ev, e => e.stopPropagation(), { passive: true });
  btn.addEventListener("click", e => { e.stopPropagation(); if (dragged) dragged = false; else start(); });

  function ready() {
    const css = make("link");
    css.rel = "stylesheet"; css.href = BASE + "feedback.css";
    css.onload = () => {        // never shown unstyled
      if (!cfg.app) console.warn("feedback: no app id. Add data-app to the script tag.");
      mounted = true; label(); hide();
      const saved = get("pos"), spot = cfg.dockBefore && document.querySelector(cfg.dockBefore);
      if (saved && saved.y >= 0 && saved.y <= 1) place(saved);
      if (spot && !saved) { btn.classList.add("docked"); spot.before(btn); }
      else { document.body.appendChild(btn); setTimeout(settle, 600); }
    };
    document.head.appendChild(css);
    setTimeout(flush, 3000);
  }
  // Any element marked data-feedback-open opens the form too: the way back if the button is hidden.
  document.addEventListener("click", e => {
    if (e.target.closest && e.target.closest("[data-feedback-open]")) { e.preventDefault(); start(); }
  });
  window.addEventListener("online", flush);

  configure(window.FeedbackIntakeConfig);
  window.FeedbackIntake = { configure, open: start, flush };
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", ready); else ready();
})();
