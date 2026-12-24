// Shared by the overlays of shorts. Load after /clutch.js.
//
//   data-text="title"          an input's text
//   data-src="logo"            an image input's address
//   data-show="logo channel"   hidden while all of these inputs are empty
//
// The accent, size (percent) and corner inputs become --accent, --size and body[data-corner].
// Short.ready(inputs => ...) runs once the page is filled. Short.play(element, frames, ms)
// animates it the way the animation input says: not at all, at the start, or again every so
// many seconds. Animations are the only motion here (no timers), so any moment of the short can
// be drawn directly.
(function () {
  "use strict";
  const stage = document.getElementById("stage");
  const body = document.body;
  // Repeats are laid out ahead, for this long.
  const LONGEST = 600;
  let inputs = {};
  let playing = [];

  function fit() {
    const shape = innerWidth === innerHeight ? "square"
      : innerWidth < innerHeight ? "portrait" : "landscape";
    for (const s of ["square", "portrait", "landscape"]) body.classList.toggle(s, s === shape);
    stage.style.transform = "scale(" + Math.min(innerWidth, innerHeight) / 1080 + ")";
  }
  addEventListener("resize", fit);
  fit();

  const empty = (id) => inputs[id] == null || inputs[id] === "";

  function fill() {
    for (const el of document.querySelectorAll("[data-text]")) {
      el.textContent = empty(el.dataset.text) ? "" : String(inputs[el.dataset.text]);
      el.classList.toggle("is-empty", empty(el.dataset.text));
    }
    for (const el of document.querySelectorAll("[data-src]")) {
      if (empty(el.dataset.src)) el.removeAttribute("src");
      else el.setAttribute("src", inputs[el.dataset.src]);
      el.classList.toggle("is-empty", empty(el.dataset.src));
    }
    for (const el of document.querySelectorAll("[data-show]")) {
      el.classList.toggle("is-empty", el.dataset.show.split(" ").every(empty));
    }
    if (inputs.accent) body.style.setProperty("--accent", inputs.accent);
    if (inputs.size) body.style.setProperty("--size", inputs.size / 100);
    body.dataset.corner = inputs.corner || "top-left";
  }

  window.Short = {
    // The seconds between repeats, at least `least` (the length of the whole motion).
    every: (least) => Math.max(Number(inputs.every) || 10, least),
    play(el, frames, ms, options) {
      if (!el || !["start", "repeat"].includes(inputs.animation)) return;
      const { again = frames, againMs = ms, easing = "ease" } = options || {};
      const add = (keys, length, delay) => playing.push(
        el.animate(keys, { duration: length, delay, easing, fill: delay ? "none" : "backwards" }));
      add(frames, ms, 0);
      if (inputs.animation !== "repeat") return;
      const every = Short.every(againMs / 1000);
      for (let at = every; at < LONGEST; at += every) add(again, againMs, at * 1000);
    },
    ready(fn) {
      window.Clutch.on("inputs", (i) => {
        inputs = i || {};
        for (const a of playing) a.cancel();
        playing = [];
        fill();
        fn(inputs);
      });
    },
  };
})();
