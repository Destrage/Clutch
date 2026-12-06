# Design: Stream variables, and pages that Clutch drives

## Variables
```rust
pub struct Variable {
    pub id: VariableId,          // stable: bindings use it, so renaming keeps them
    pub name: String,            // unique in the setup; used by {name} and the API
    pub value: VarValue,         // its variant is the type
    pub options: Vec<String>,    // a choice's options
    pub filter: FileFilter,      // a file's kind: any, image, video, audio
    pub shared: bool,            // same in every setup (shared file)
}
pub enum VarValue {
    Text(String), Number(f64), Toggle(bool), Color(Rgba8), File(String),
    Choice(String), List(Vec<String>), Countdown(Countdown),
}
```
- `Project.variables: Vec<Variable>` (`serde(default)`, in panel order).
- Countdown values are an end time (`ends_at_ms`) or paused time left, so every page and canvas
  shows the same number; starting one stores its end, stopping stores neither.
- Built-in read-only values (`uptime`, `time`, `title`, `category`) are provided by the app,
  listed in the panel greyed out, bindable and usable in placeholders, never stored.

### Shared variables
Like shared macros: `variables.json` next to the setups keeps the shared ones. A setup keeps a
copy (older versions still open it); opening a setup replaces its shared variables from the
file, matching by id, then by name (keeping the setup's id, so its bindings hold). A change
to a shared variable is saved to the file.

## Commands
- `SetVariables { set: Vec<(VariableId, VarValue)> }`: Apply sends one, so it is one undo step.
  Values must fit the variable (type, and a choice's options).
- `AddVariable`, `RemoveVariable` (unbinds the settings that used it, which go back to their
  own values), `UpdateVariable` (name, value, options, filter, sharing; the panel converts the
  value when the type changes), `MoveVariable`.
- `BindSetting { source, key, variable: Option<VariableId> }`.
- `Change::VariablesChanged { ids, values }`; `values` is set only by `SetVariables`, so
  "Variable changes" fires for new values, not renames.
- `Command::set_variable(project, name, json)` reads a value as the variable's type (`"3"` for a
  number, lines for a list) and says what fits when it doesn't; macros, the API and pages use it.

## Binding
- `SourceDef.bindings: BTreeMap<String, VariableId>` (setting key to variable), `serde(default)`.
- The engine resolves before every `update`/create: the source gets its settings with each bound
  key replaced by the variable's value in the setting's form:

| Variable | Fits settings of kind | Sent as |
|---|---|---|
| Text | Text, Select (when an option matches), Font | string |
| Number | Int, Float (clamped), Text | number |
| Toggle | Bool | bool |
| Color | Color, Gradient (solid) | `Rgba8` |
| File | Path (matching filter) | path string |
| Choice | Select, Text | string |
| List | Text (multiline) | lines joined with `\n` |
| Countdown | Text | `mm:ss`, updated once a second |

- When variables change, the engine updates only the sources whose bindings use them.
- The stored settings keep the last fixed value, so unbinding returns to it.
- The Inspector shows, per setting, a link button; a bound setting shows the variable's name and
  value instead of its editor, with "Unbind" and "Open in Variables".

## Variables panel
- A dock in the studio, opened like the Soundboard (toolbar button, `variables.toggle` action).
- Rows: name, type icon, editor for the type, a "shared" mark, how many settings use it.
- Pending edits live in the app (not the project) until **Apply** (one `SetVariables`).
  **Revert** drops them. A row with a pending edit is marked. Countdown Start/Stop act at once.
- "Add variable" (name and type), rename, retype, reorder, share, remove (says what it unbinds).

## Pages
### Serving
- "Serve through Clutch" on a browser source with a local file (on by itself with a
  `clutch.json`): served at `http://127.0.0.1:<port>/p/<token>/<source-id>/<file>`. The token is
  in the path so relative links work. Only files inside the page's folder are served (`..`,
  encoded `..`, backslashes, absolute paths and links leading outside get 404).
- `/clutch.js` (no token needed: it holds nothing private) reads the token and source from the
  page's own address.

### Inputs (`clutch.json`)
```json
{ "name": "Starting Soon",
  "inputs": [
    { "id": "title", "type": "text", "label": "Title", "default": "Starting soon" },
    { "id": "game", "type": "text", "label": "Game tonight", "variable": "game" },
    { "id": "start", "type": "countdown", "label": "Starting in", "variable": "start" },
    { "id": "logo", "type": "image", "label": "Logo", "variable": "logo" } ],
  "audio": { "source": "Music", "bands": 32 } }
```
- Inputs become settings `field_<id>` of the browser source, of the matching kind, so they are
  bindable like any setting. (`fields` is read as `inputs` too.)
- `"variable"` suggests a name. **Connect to variables** (a button on the source) binds each
  such input to the variable of that name, creating missing ones with the input's type and
  default, as one undo step.
- A countdown input is a text setting; bound to a countdown variable it holds `{name}`, and the
  page gets that countdown's `{ ends_at_ms, paused_left_ms }`. Unbound, it isn't running.

### Messages
| type | when | body |
|---|---|---|
| `config` | connect, on change | the page's inputs, resolved (`Clutch.on("inputs")`) |
| `variables` | connect, on change | every variable by name, with `title` and `category` |
| `error` | a refused `set` | `{ name, message }` |
| `air` | connect, on change | `{ on, canvas, width, height, canvases }` |
| `outputs` | connect, on change | `{ streaming, started_at_ms, recording, recording_started_at_ms }` |
| `transition` | on a scene change | `{ to_scene, kind, duration_ms, point_ms }` |
| `audio` | ~30 Hz, only if asked | `{ level, peak, bands }` |

### Pages setting variables
With "Page can change variables" on, a page may send `{ "type": "set", "name", "value" }`
(`Clutch.set(name, value)`). The server queues it; the app checks the source allows it and the
value fits, then applies it as a command (no Apply step: the page is the one editing). Refused
sets are answered with an `error` message. Between sends, the page's socket is read with a 1 ms
timeout, so messages to the page still go out at once.

## On air, slowing down, sound
- On air: a canvas's on-air scene shows the source (visible items, groups too); checked 4 times a
  second and at once on a scene change.
- Slow down: the browser host caps the page's frame rate at 1 after the transition plus half a
  second; lifted at once when on air or in the Preview. Reload when shown: on the off-to-on edge.
- Sound: while a page that asks is connected, a mixer sink copies the source (or canvas mix)
  into a lock-free ring; a worker runs a Hann-windowed 1024-point FFT about 30 times a second
  into log bands (40 Hz to 16 kHz). Nothing runs when no page asks.

## Placeholders
`{name}` is the variable's value as text, `{countdown:name}` (or `{name}` for a countdown) is
`mm:ss`, `{uptime}`, `{time}`; `{{` and `}}` write braces; unknown names stay as typed. Text with
placeholders redraws only when what it shows changes.

## Migration from the first version of this branch
`Project.info` was never released; it is read into variables (text, number, countdown) if found.

## Alternatives considered
- **Values only inside pages** (the first version of this branch): pages decided which values
  existed, so the list depended on the pages, and only pages could use them.
- **Placeholders only:** works for text, not for files, colors or numbers.
