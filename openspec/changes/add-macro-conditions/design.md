# Design: add-macro-conditions

## Model
```rust
Step::If { when: Condition, then: Vec<Step>, otherwise: Vec<Step> }

enum Condition {
    Variable { key: String, test: Test, value: String },
    SceneOnProgram { scene: SceneId },
    OutputRunning { output: OutputKind },
}
enum Test { Is, IsNot, Contains, Empty, NotEmpty, More, Less, On, Off, Running, Stopped }
```
JSON: `{"type":"if","when":{"type":"variable","key":"game","test":"is","value":"Apex"},
"then":[…],"otherwise":[…]}`. `otherwise` is skipped when empty.

## Comparing
- The variable is read as it is when the If runs (applied values, not the panel's waiting
  edits). Built-ins (`title`, `category`, `uptime`, `time`) can be checked too.
- Text, choice and file: `is` and `is not` ignore case and surrounding spaces. `contains` looks
  inside the text. A list's `contains` checks for a matching line.
- Number: the value is read as a number. `is` compares numbers, so `2` and `2.0` are equal.
- On/off: `on` and `off`. Countdown: `running` and `stopped`.
- A test that doesn't fit the variable's type, or a variable that doesn't exist, makes the
  condition false and records a macro error ("“game” is text: it can't be more than"), like a
  step that fails. The Otherwise branch then runs. That way one missing variable doesn't stop
  the rest of the macro.

## Runner
A run now keeps a stack of frames `(path to a step list, index)` instead of one index. When a
step is an If, the runner checks the condition and pushes the chosen branch. When a list ends,
the runner pops back to its parent. Waits inside a branch work as they do at the top level. The
macro is looked up again on every advance, as it is today. If an edit removes the branch being
run, the run ends.

Steps that set variables take effect at once, so an If after a Set variable sees the new
value. A step that sets the variable a "Variable changes" trigger watches starts that macro
again only after the run ends, as today.

## Editor
Slint can't nest a component inside itself, so the editor shows the tree as flat rows:
`StepRow` gains `depth` and `role` (`step`, `if`, `otherwise`, `end`). The Rust side turns the
tree into rows and back by path. Moving a step up or down past an If's edge moves it into or
out of the branch, one level at a time. Removing an If asks first when it holds steps.

## Unknown steps
`Macro.steps` loads through a lenient reader. A step whose `type` isn't known is kept as raw
JSON (`Step::Unknown(Value)`) and written back unchanged. The macro keeps its on/off switch
(so the setting survives the round trip), but the runner won't start it and shows "it has a
step from a newer version of Clutch". Releases from this one on can then open setups whose
macros use steps added later.
