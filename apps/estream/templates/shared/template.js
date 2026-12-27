// Shared by every Clutch template page: fills the page from its inputs (bound to the setup's
// stream variables) and keeps it current. Load after /clutch.js.
//
//   data-text="topic"         the input's text (topic falls back to the stream title, game
//                             to the category)
//   data-src="logo"           an image's address
//   data-show="next_stream"   hidden while the input is empty
//   data-rotate="lines"       one line of a list at a time, changing every 7 seconds
//   data-each="socials"       one child per item: the first child is the pattern, its
//                             [data-item] gets the text
//   data-countdown="starting" mm:ss left (h:mm:ss over an hour); hidden while unset
//   data-done="starting"      shown once that countdown has ended (or has none)
//   data-tape                 its one child repeated to fill twice the stage's width, for a strip
//                             that slides by half its length without a gap
//   data-bars                 children sized by the audio spectrum (clutch.json asks for audio)
//
// The accent input sets the CSS variable --accent (and --accent-rgb for rgba()).
(function () {
  "use strict";
  const stage = document.getElementById("stage");
  let inputs = {};
  let vars = {};

  // The stage is 1920x1080 (1080x1920 on a vertical page), or the size in its data-size
  // ("540x84"), for small pages such as the name plate. On a page wider than 2:1 it is 1080
  // high and as wide as the page needs, with "wide" on the body.
  const fixed = /^(\d+)x(\d+)$/.exec(stage.dataset.size || "");
  function fit() {
    const portrait = !fixed && innerHeight > innerWidth;
    document.body.classList.toggle("portrait", portrait);
    document.body.classList.toggle("landscape", !portrait);
    const wide = !fixed && innerWidth > 2 * innerHeight;
    document.body.classList.toggle("wide", wide);
    const w = fixed ? +fixed[1] : portrait ? 1080 : wide ? 1080 * innerWidth / innerHeight : 1920;
    const h = fixed ? +fixed[2] : portrait ? 1920 : 1080;
    stage.style.width = w + "px";
    stage.style.height = h + "px";
    const s = Math.min(innerWidth / w, innerHeight / h);
    stage.style.transform = "translate(" + (innerWidth - w * s) / 2 + "px," +
      (innerHeight - h * s) / 2 + "px) scale(" + s + ")";
  }
  addEventListener("resize", () => { fit(); tapes(); });
  fit();

  function empty(v) {
    return v == null || v === "" || (Array.isArray(v) && v.length === 0);
  }

  function value(key) {
    let v = inputs[key];
    if (empty(v) && key === "topic") v = vars.title;
    if (empty(v) && key === "game") v = vars.category;
    if (Array.isArray(v)) v = v.filter((x) => String(x).trim() !== "");
    return v;
  }

  // "#rrggbb" or "rgba(r, g, b, a)" as [r, g, b].
  function hex(c) {
    const s = String(c || "");
    const m = /^#?([0-9a-f]{6})/i.exec(s);
    if (m) {
      const n = parseInt(m[1], 16);
      return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
    }
    const r = /rgba?\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)/i.exec(s);
    return r ? [+r[1], +r[2], +r[3]] : null;
  }

  function render() {
    const accent = value("accent");
    const rgb = hex(accent);
    if (rgb) {
      document.documentElement.style.setProperty("--accent", "rgb(" + rgb.join(",") + ")");
      document.documentElement.style.setProperty("--accent-rgb", rgb.join(","));
    }
    for (const el of document.querySelectorAll("[data-text]")) {
      const v = value(el.dataset.text);
      el.textContent = empty(v) ? "" : String(v);
      el.classList.toggle("is-empty", empty(v) && !el.hasAttribute("data-keep"));
    }
    for (const el of document.querySelectorAll("[data-src]")) {
      const v = value(el.dataset.src);
      if (empty(v)) {
        el.removeAttribute("src");
      } else if (el.getAttribute("src") !== v) {
        el.setAttribute("src", v);
      }
      el.classList.toggle("is-empty", empty(v));
    }
    for (const el of document.querySelectorAll("[data-show]")) {
      el.classList.toggle("is-empty", el.dataset.show.split(" ").every((k) => empty(value(k))));
    }
    for (const el of document.querySelectorAll("[data-each]")) {
      const items = value(el.dataset.each) || [];
      if (!el._pattern) el._pattern = el.firstElementChild && el.firstElementChild.cloneNode(true);
      if (!el._pattern) continue;
      el.replaceChildren(...[].concat(items).map((text) => {
        const node = el._pattern.cloneNode(true);
        const slot = node.querySelector("[data-item]") || node;
        slot.textContent = String(text);
        return node;
      }));
      el.classList.toggle("is-empty", [].concat(items).length === 0);
    }
    tapes();
    rotate(false);
    tick();
  }

  // Strips that slide by half their length: enough copies for any width and text, at one speed.
  function tapes() {
    for (const el of document.querySelectorAll("[data-tape]")) {
      const one = el.firstElementChild;
      const width = one ? one.offsetWidth : 0;
      if (!width) continue;
      const half = Math.ceil(stage.offsetWidth / width) + 1;
      if (el.children.length !== half * 2) {
        el.replaceChildren(one, ...Array.from({ length: half * 2 - 1 }, () => one.cloneNode(true)));
      }
      el.style.animationDuration = Math.round(half * width / 43) + "s";
    }
  }
  if (document.fonts) document.fonts.ready.then(tapes);

  // Rotating lines.
  let turn = 0;
  function rotate(next) {
    for (const el of document.querySelectorAll("[data-rotate]")) {
      const items = [].concat(value(el.dataset.rotate) || []);
      el.classList.toggle("is-empty", items.length === 0);
      if (items.length === 0) continue;
      const text = items[turn % items.length];
      if (!next) {
        el.textContent = text;
        continue;
      }
      if (items.length < 2) continue;
      el.classList.add("out");
      setTimeout(() => {
        el.textContent = text;
        el.classList.remove("out");
      }, 600);
    }
  }
  setInterval(() => {
    turn += 1;
    rotate(true);
  }, 7000);

  // Countdowns.
  function clock(ms) {
    const s = Math.ceil(ms / 1000);
    const h = Math.floor(s / 3600);
    const m = Math.floor((s % 3600) / 60);
    const sec = s % 60;
    const two = (n) => String(n).padStart(2, "0");
    return h > 0 ? h + ":" + two(m) + ":" + two(sec) : two(m) + ":" + two(sec);
  }
  function tick() {
    for (const el of document.querySelectorAll("[data-countdown]")) {
      const c = inputs[el.dataset.countdown];
      const set = c && (c.ends_at_ms != null || c.paused_left_ms != null);
      const left = set ? window.Clutch.remaining(c) : 0;
      el.textContent = clock(left);
      el.classList.toggle("is-empty", !set || left <= 0);
    }
    for (const el of document.querySelectorAll("[data-done]")) {
      const c = inputs[el.dataset.done];
      const set = c && (c.ends_at_ms != null || c.paused_left_ms != null);
      el.classList.toggle("is-empty", set && window.Clutch.remaining(c) > 0);
    }
  }
  setInterval(tick, 250);

  // Audio bars.
  const bars = document.querySelector("[data-bars]");
  let smooth = [];
  function audio(a) {
    if (!bars || !a || !a.bands) return;
    const kids = bars.children;
    for (let i = 0; i < kids.length; i++) {
      const band = a.bands[Math.floor((i / kids.length) * a.bands.length)] || 0;
      smooth[i] = Math.max(band, (smooth[i] || 0) * 0.86);
      kids[i].style.transform = "scaleY(" + Math.max(0.04, Math.min(1, smooth[i])).toFixed(3) + ")";
    }
  }

  window.Clutch
    .on("inputs", (i) => { inputs = i || {}; render(); })
    .on("variables", (v) => { vars = v || {}; render(); })
    .on("air", (a) => { document.body.classList.toggle("off-air", !!a && a.on === false); })
    .on("audio", audio);
  render();
})();
