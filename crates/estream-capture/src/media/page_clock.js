// The page clock: runs before a page's own scripts and gives it a time Clutch sets, instead of
// the wall clock, so a page can be drawn at any moment of a short. The frame around the page
// (page_clock.html) calls __clutchClock.
//
// Driven: performance.now, Date, setTimeout, setInterval, requestAnimationFrame, and CSS and Web
// Animations and transitions, and animated GIF, PNG and WebP files in <img> elements (each
// becomes a <canvas> with the same id, classes and style). Not driven: video and audio.
(function () {
  "use strict";
  const FRAME = 1000 / 60;
  const RealDate = Date;
  const epoch = RealDate.now();
  let now = 0;
  // A page that ran timers, frame callbacks or transitions can't go back, only start over.
  let oneWay = false;

  performance.now = () => now;
  class PageDate extends RealDate {
    constructor(...args) {
      if (args.length === 0) super(epoch + now);
      else super(...args);
    }
    static now() { return epoch + now; }
  }
  window.Date = PageDate;

  let nextId = 1;
  const timers = new Map();
  let frames = new Map();

  function call(fn, args) {
    try {
      if (typeof fn === "function") fn.apply(window, args);
      else (0, eval)(String(fn));
    } catch (e) { console.error(e); }
  }
  function add(fn, ms, args, repeat) {
    const wait = Math.max(repeat ? 4 : 0, Number(ms) || 0);
    timers.set(nextId, { fn, args, due: now + wait, every: repeat ? wait : 0 });
    oneWay = true;
    return nextId++;
  }
  window.setTimeout = (fn, ms, ...args) => add(fn, ms, args, false);
  window.setInterval = (fn, ms, ...args) => add(fn, ms, args, true);
  window.clearTimeout = window.clearInterval = (id) => { timers.delete(id); };
  window.requestAnimationFrame = (fn) => {
    frames.set(nextId, fn);
    oneWay = true;
    return nextId++;
  };
  window.cancelAnimationFrame = (id) => { frames.delete(id); };

  // Animations seen so far, with the time each began. Kept after they end, so time can go back.
  const animations = new Map();

  function findAnimations() {
    for (const a of document.getAnimations()) {
      // One the page itself paused stays as it is.
      if (animations.has(a) || a.playState === "paused") continue;
      if (window.CSSTransition && a instanceof CSSTransition) oneWay = true;
      a.pause();
      animations.set(a, now);
    }
  }

  function showAnimations() {
    for (const [a, born] of animations) {
      // Cancelled: the page took it away.
      if (a.playState === "idle") {
        animations.delete(a);
        continue;
      }
      const end = a.effect ? a.effect.getComputedTiming().endTime : 0;
      const at = now - born;
      if (at >= end) {
        // Finishing tells the page (animationend, finished).
        if (a.playState !== "finished") a.finish();
      } else {
        if (a.playState !== "paused") a.pause();
        a.currentTime = at;
      }
    }
  }

  function nextTimer(until) {
    let best = null;
    for (const [id, t] of timers) {
      if (t.due <= until && (!best || t.due < best[1].due)) best = [id, t];
    }
    return best;
  }

  function runTimers(until) {
    for (let n = 0; n < 100000; n++) {
      const next = nextTimer(until);
      if (!next) return;
      const [id, t] = next;
      now = Math.max(now, t.due);
      if (t.every) t.due += t.every;
      else timers.delete(id);
      call(t.fn, t.args);
      findAnimations();
    }
  }

  function runFrames() {
    const due = frames;
    frames = new Map();
    for (const fn of due.values()) call(fn, [now]);
  }

  // Animated image files: their frames, decoded up front and drawn at the page's time.
  const movies = [];
  const MAX_FRAMES = 600;
  const MAX_SIDE = 1080;

  async function openMovie(img) {
    if (!window.ImageDecoder || !img.currentSrc) return;
    const file = await fetch(img.currentSrc);
    const type = (file.headers.get("Content-Type") || "").split(";")[0];
    if (!(await ImageDecoder.isTypeSupported(type))) return;
    const decoder = new ImageDecoder({ data: await file.arrayBuffer(), type });
    await decoder.tracks.ready;
    await decoder.completed;
    const track = decoder.tracks.selectedTrack;
    if (!track || !track.animated || track.frameCount > MAX_FRAMES) return;
    const scale = Math.min(1, MAX_SIDE / Math.max(img.naturalWidth, img.naturalHeight));
    const size = {
      resizeWidth: Math.max(1, Math.round(img.naturalWidth * scale)),
      resizeHeight: Math.max(1, Math.round(img.naturalHeight * scale)),
      resizeQuality: "high",
    };
    const pictures = [];
    let end = 0;
    for (let i = 0; i < track.frameCount; i++) {
      const { image } = await decoder.decode({ frameIndex: i });
      // Browsers show frames without a length (or a tiny one) for 100 ms.
      const ms = (image.duration || 0) / 1000;
      end += ms > 10 ? ms : 100;
      pictures.push({ until: end, bitmap: await createImageBitmap(image, size) });
      image.close();
    }
    const canvas = document.createElement("canvas");
    for (const a of img.attributes) if (a.name !== "src") canvas.setAttribute(a.name, a.value);
    canvas.width = size.resizeWidth;
    canvas.height = size.resizeHeight;
    img.replaceWith(canvas);
    const plays = track.repetitionCount + 1;
    movies.push({ pictures, length: end, plays, pen: canvas.getContext("2d"), shown: -1, next: 0 });
    decoder.close();
  }

  function showMovies() {
    for (const m of movies) {
      const over = now >= m.length * m.plays;
      const at = now % m.length;
      const i = over ? m.pictures.length - 1 : m.pictures.findIndex((p) => at < p.until);
      m.next = over ? Infinity : now - at + m.pictures[i].until;
      if (i === m.shown) continue;
      m.shown = i;
      m.pen.clearRect(0, 0, m.pen.canvas.width, m.pen.canvas.height);
      m.pen.drawImage(m.pictures[i].bitmap, 0, 0);
    }
  }

  // How long the picture stays as it is: the time it may next change (Infinity: never).
  function stillUntil() {
    if (frames.size > 0) return now;
    let until = Infinity;
    for (const t of timers.values()) until = Math.min(until, t.due);
    for (const m of movies) until = Math.min(until, m.next);
    for (const [a, born] of animations) {
      if (a.playState === "idle" || !a.effect) continue;
      const timing = a.effect.getComputedTiming();
      const at = now - born;
      if (at >= timing.endTime) continue;
      if (at >= timing.delay) return now;
      until = Math.min(until, born + timing.delay);
    }
    return until;
  }

  window.__clutchClock = {
    // Whether the page can show time t (ms) without starting over.
    reaches: (t) => t >= now || !oneWay,
    // Shows time t and returns the time until which nothing changes.
    show(t) {
      findAnimations();
      // Pages that draw frame by frame get every frame of a jump.
      while (frames.size > 0 && t - now > FRAME * 1.5) {
        runTimers(now + FRAME);
        now += FRAME;
        runFrames();
        findAnimations();
      }
      runTimers(t);
      now = t;
      showAnimations();
      runFrames();
      findAnimations();
      showAnimations();
      showMovies();
      return stillUntil();
    },
    // Resolves once fonts and images can be drawn at once.
    async ready() {
      await document.fonts.ready;
      const images = [...document.images];
      for (const img of images) img.decoding = "sync";
      await Promise.all(images.map((img) => img.decode().catch(() => {})));
      // A file that can't be opened this way stays an ordinary image.
      await Promise.all(images.map((img) => openMovie(img).catch(() => {})));
    },
  };
})();
