// Clutch page script. Load it with <script src="/clutch.js"></script> in a page that Clutch
// serves (a browser source with a local file and "Serve through Clutch", or a clutch.json).
//
//   Clutch.on("fields", f => ...)      the page's fields from clutch.json, as edited in Clutch
//   Clutch.on("info", i => ...)        the setup's shared stream info (game, countdowns, ...)
//   Clutch.on("air", a => ...)         { on, canvas, width, height }: is this page on air?
//   Clutch.on("outputs", o => ...)     { streaming, recording, started_at_ms }
//   Clutch.on("transition", t => ...)  { to_scene, kind, duration_ms, point_ms }
//   Clutch.on("audio", a => ...)       { level, peak, bands }, when clutch.json asks for audio
//
// Handlers for fields, info, air and outputs are also called at once with the latest value.
// Clutch.fields, Clutch.info, Clutch.air and Clutch.outputs hold the latest values.
// Clutch.remaining(countdown) gives a countdown's milliseconds left (0 when done or unset).
(function () {
  "use strict";
  const m = location.pathname.match(/^\/p\/([^/]+)\/([^/]+)\//);
  const q = new URLSearchParams(location.search);
  const token = m ? m[1] : q.get("t");
  const source = m ? decodeURIComponent(m[2]) : q.get("source");
  const handlers = {};
  const state = { fields: null, info: null, air: null, outputs: null };

  function emit(type, data) {
    for (const fn of handlers[type] || []) {
      try { fn(data); } catch (e) { console.error(e); }
    }
  }

  function receive(text) {
    let msg;
    try { msg = JSON.parse(text); } catch (e) { return; }
    let type = msg.type;
    let data = msg[type];
    // Clutch's own pages call their settings "config".
    if (type === "config") { type = "fields"; data = msg.config; }
    if (data === undefined) data = msg;
    if (type in state) state[type] = data;
    emit(type, data);
  }

  let delay = 500;
  function connect() {
    if (!token) {
      console.warn("Clutch: this page isn't served by Clutch, so it gets no fields or live state");
      return;
    }
    const ws = new WebSocket(
      "ws://" + location.host + "/ws?t=" + encodeURIComponent(token) +
      "&source=" + encodeURIComponent(source || ""));
    ws.onopen = () => { delay = 500; };
    ws.onmessage = (e) => receive(e.data);
    ws.onclose = () => {
      setTimeout(connect, delay);
      delay = Math.min(delay * 2, 5000);
    };
  }

  window.Clutch = {
    on(type, fn) {
      (handlers[type] = handlers[type] || []).push(fn);
      if (state[type] != null) {
        try { fn(state[type]); } catch (e) { console.error(e); }
      }
      return this;
    },
    get fields() { return state.fields || {}; },
    get info() { return state.info || {}; },
    get air() { return state.air; },
    get outputs() { return state.outputs; },
    remaining(countdown) {
      if (!countdown) return 0;
      if (countdown.paused_left_ms != null) return Math.max(0, countdown.paused_left_ms);
      if (countdown.ends_at_ms == null) return 0;
      return Math.max(0, countdown.ends_at_ms - Date.now());
    },
  };
  connect();
})();
