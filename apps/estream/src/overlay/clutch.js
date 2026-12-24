// Clutch page script. Load it with <script src="/clutch.js"></script> in a page that Clutch
// serves (a browser source with a local file and "Serve through Clutch", or a clutch.json).
//
//   Clutch.on("inputs", i => ...)      the page's inputs from clutch.json, as set or bound in Clutch
//   Clutch.on("variables", v => ...)   every stream variable by name (game, countdowns, title...)
//   Clutch.on("air", a => ...)         { on, canvas, width, height }: is this page on air?
//   Clutch.on("outputs", o => ...)     { streaming, recording, started_at_ms }
//   Clutch.on("transition", t => ...)  { to_scene, kind, duration_ms, point_ms }
//   Clutch.on("audio", a => ...)       { level, peak, bands }, when clutch.json asks for audio
//   Clutch.on("error", e => ...)       why Clutch refused a Clutch.set
//
// Handlers for inputs, variables, air and outputs are also called at once with the latest value.
// Clutch.inputs, Clutch.variables, Clutch.air and Clutch.outputs hold the latest values.
// Clutch.remaining(countdown) gives a countdown's milliseconds left (0 when done or unset).
// Clutch.set(name, value) changes a variable, when the source lets its page do that.
(function () {
  "use strict";
  const m = location.pathname.match(/^\/p\/([^/]+)\/([^/]+)\//);
  const q = new URLSearchParams(location.search);
  const token = m ? m[1] : q.get("t");
  const source = m ? decodeURIComponent(m[2]) : q.get("source");
  const handlers = {};
  const state = { inputs: null, variables: null, air: null, outputs: null };
  let socket = null;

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
    if (type === "config") { type = "inputs"; data = msg.config; }
    if (data === undefined) data = msg;
    if (type in state) state[type] = data;
    emit(type, data);
  }

  // Overlays of shorts get their inputs with the page and nothing live.
  const fixed = window.__clutchInputs;
  if (fixed) state.inputs = fixed;

  let delay = 500;
  function connect() {
    if (fixed) return;
    if (!token) {
      console.warn("Clutch: this page isn't served by Clutch, so it gets no inputs or live state");
      return;
    }
    const ws = new WebSocket(
      "ws://" + location.host + "/ws?t=" + encodeURIComponent(token) +
      "&source=" + encodeURIComponent(source || ""));
    ws.onopen = () => { delay = 500; socket = ws; };
    ws.onmessage = (e) => receive(e.data);
    ws.onclose = () => {
      socket = null;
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
    get inputs() { return state.inputs || {}; },
    get variables() { return state.variables || {}; },
    get air() { return state.air; },
    get outputs() { return state.outputs; },
    remaining(countdown) {
      if (!countdown) return 0;
      if (countdown.paused_left_ms != null) return Math.max(0, countdown.paused_left_ms);
      if (countdown.ends_at_ms == null) return 0;
      return Math.max(0, countdown.ends_at_ms - Date.now());
    },
    set(name, value) {
      if (!socket) return false;
      socket.send(JSON.stringify({ type: "set", name: String(name), value: value }));
      return true;
    },
  };
  connect();
})();
