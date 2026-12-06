//! A macro's steps as the editor's flat rows: If steps become an If row, their Then steps, an
//! Otherwise row, their Otherwise steps and an End row, each branch one level deeper. Edits
//! name a row; these find its step and move steps in and out of branches.

use estream_project::Step;

/// Where a step sits: the Ifs above it (each by index, and `true` for its Then branch), then
/// its index in that list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pos {
    pub parents: Vec<(usize, bool)>,
    pub index: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Step,
    If,
    Otherwise,
    End,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// The step (for Otherwise and End rows, their If).
    pub pos: Pos,
    pub role: Role,
    pub depth: usize,
}

pub fn rows(steps: &[Step]) -> Vec<Row> {
    let mut out = Vec::new();
    push(&mut out, steps, &[], 0);
    out
}

fn push(out: &mut Vec<Row>, steps: &[Step], parents: &[(usize, bool)], depth: usize) {
    for (index, step) in steps.iter().enumerate() {
        let pos = Pos {
            parents: parents.to_vec(),
            index,
        };
        let row = |role| Row {
            pos: pos.clone(),
            role,
            depth,
        };
        if let Step::If {
            then, otherwise, ..
        } = step
        {
            let inner = |then: bool| {
                let mut p = parents.to_vec();
                p.push((index, then));
                p
            };
            out.push(row(Role::If));
            push(out, then, &inner(true), depth + 1);
            out.push(row(Role::Otherwise));
            push(out, otherwise, &inner(false), depth + 1);
            out.push(row(Role::End));
        } else {
            out.push(row(Role::Step));
        }
    }
}

/// The list the Ifs in `parents` lead to.
fn list_mut<'a>(steps: &'a mut Vec<Step>, parents: &[(usize, bool)]) -> Option<&'a mut Vec<Step>> {
    let mut list = steps;
    for (i, then) in parents {
        match list.get_mut(*i)? {
            Step::If {
                then: yes,
                otherwise,
                ..
            } => list = if *then { yes } else { otherwise },
            _ => return None,
        }
    }
    Some(list)
}

fn row_at(steps: &[Step], row: usize) -> Option<Row> {
    rows(steps).into_iter().nth(row)
}

/// The step of row `row` (a step row or an If row).
pub fn step_mut(steps: &mut Vec<Step>, row: usize) -> Option<&mut Step> {
    let r = row_at(steps, row).filter(|r| matches!(r.role, Role::Step | Role::If))?;
    list_mut(steps, &r.pos.parents)?.get_mut(r.pos.index)
}

/// The condition of the If whose branch row `row` opens, and whether it's the Then branch
/// (an If row) or the Otherwise branch (an Otherwise row).
pub fn branch_of(steps: &[Step], row: usize) -> Option<(estream_project::Condition, bool)> {
    let r = row_at(steps, row).filter(|r| matches!(r.role, Role::If | Role::Otherwise))?;
    let mut list = steps;
    for (i, then) in &r.pos.parents {
        match list.get(*i)? {
            Step::If {
                then: yes,
                otherwise,
                ..
            } => list = if *then { yes } else { otherwise },
            _ => return None,
        }
    }
    match list.get(r.pos.index)? {
        Step::If { when, .. } => Some((when.clone(), r.role == Role::If)),
        _ => None,
    }
}

/// Adds `step` at the end of the branch row `target` opens (an If row: its Then; an Otherwise
/// row: its Otherwise), or at the end of the macro.
pub fn add(steps: &mut Vec<Step>, target: Option<usize>, step: Step) {
    let branch = target
        .and_then(|t| row_at(steps, t))
        .and_then(|r| match r.role {
            Role::If | Role::Otherwise => {
                let mut p = r.pos.parents;
                p.push((r.pos.index, r.role == Role::If));
                Some(p)
            }
            _ => None,
        });
    match branch.and_then(|p| list_mut(steps, &p)) {
        Some(list) => list.push(step),
        None => steps.push(step),
    }
}

/// Removes the step of row `row` (an If goes with its steps).
pub fn remove(steps: &mut Vec<Step>, row: usize) -> Option<Step> {
    let r = row_at(steps, row).filter(|r| matches!(r.role, Role::Step | Role::If))?;
    let list = list_mut(steps, &r.pos.parents)?;
    (r.pos.index < list.len()).then(|| list.remove(r.pos.index))
}

/// Puts a copy of the step of row `row` (an If with its steps) right after it. Returns the
/// copy's row.
pub fn duplicate(steps: &mut Vec<Step>, row: usize) -> Option<usize> {
    let r = row_at(steps, row).filter(|r| matches!(r.role, Role::Step | Role::If))?;
    let list = list_mut(steps, &r.pos.parents)?;
    let copy = list.get(r.pos.index)?.clone();
    let rows_of_step = rows(std::slice::from_ref(&copy)).len();
    list.insert(r.pos.index + 1, copy);
    Some(row + rows_of_step)
}

/// How many steps an If holds, its inner Ifs' steps too.
pub fn inside(step: &Step) -> usize {
    let mut n = 0;
    if let Step::If {
        then, otherwise, ..
    } = step
    {
        estream_project::walk_steps(then, &mut |_| n += 1);
        estream_project::walk_steps(otherwise, &mut |_| n += 1);
    }
    n
}

/// Moves the step of row `row` one row up: past a sibling, into the end of the If above it
/// (its Otherwise), from the start of an Otherwise to the end of its Then, or from the start
/// of a Then out before its If. False when it can't go further.
pub fn move_up(steps: &mut Vec<Step>, row: usize) -> bool {
    let Some(r) = row_at(steps, row).filter(|r| matches!(r.role, Role::Step | Role::If)) else {
        return false;
    };
    let (parents, i) = (r.pos.parents, r.pos.index);
    if i > 0 {
        let Some(list) = list_mut(steps, &parents) else {
            return false;
        };
        if matches!(list[i - 1], Step::If { .. }) {
            let step = list.remove(i);
            if let Step::If { otherwise, .. } = &mut list[i - 1] {
                otherwise.push(step);
            }
        } else {
            list.swap(i - 1, i);
        }
        return true;
    }
    let Some((&(at, then), outer)) = parents.split_last() else {
        return false;
    };
    let Some(parent) = list_mut(steps, outer) else {
        return false;
    };
    let Some(Step::If {
        then: yes,
        otherwise,
        ..
    }) = parent.get_mut(at)
    else {
        return false;
    };
    if then {
        let step = yes.remove(0);
        parent.insert(at, step);
    } else {
        let step = otherwise.remove(0);
        yes.push(step);
    }
    true
}

/// Moves the step of row `row` one row down: the mirror of [`move_up`].
pub fn move_down(steps: &mut Vec<Step>, row: usize) -> bool {
    let Some(r) = row_at(steps, row).filter(|r| matches!(r.role, Role::Step | Role::If)) else {
        return false;
    };
    let (parents, i) = (r.pos.parents, r.pos.index);
    let Some(list) = list_mut(steps, &parents) else {
        return false;
    };
    if i + 1 < list.len() {
        if matches!(list[i + 1], Step::If { .. }) {
            let step = list.remove(i);
            if let Step::If { then, .. } = &mut list[i] {
                then.insert(0, step);
            }
        } else {
            list.swap(i, i + 1);
        }
        return true;
    }
    let Some((&(at, then), outer)) = parents.split_last() else {
        return false;
    };
    let Some(parent) = list_mut(steps, outer) else {
        return false;
    };
    let Some(Step::If {
        then: yes,
        otherwise,
        ..
    }) = parent.get_mut(at)
    else {
        return false;
    };
    if then {
        let Some(step) = yes.pop() else { return false };
        otherwise.insert(0, step);
    } else {
        let Some(step) = otherwise.pop() else {
            return false;
        };
        parent.insert(at + 1, step);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use estream_project::Condition;

    fn act(id: &str) -> Step {
        Step::Action { id: id.into() }
    }

    fn when(then: Vec<Step>, otherwise: Vec<Step>) -> Step {
        Step::If {
            when: Condition::default(),
            then,
            otherwise,
        }
    }

    /// The rows as text: `a`, `if`, `else`, `end`, indented by depth.
    fn show(steps: &[Step]) -> Vec<String> {
        let all = rows(steps);
        all.iter()
            .map(|r| {
                let name = match r.role {
                    Role::If => "if".to_owned(),
                    Role::Otherwise => "else".to_owned(),
                    Role::End => "end".to_owned(),
                    Role::Step => {
                        let mut s = steps.to_vec();
                        let i = all.iter().position(|x| x == r).unwrap_or(0);
                        match step_mut(&mut s, i) {
                            Some(Step::Action { id }) => id.clone(),
                            _ => "?".into(),
                        }
                    }
                };
                format!("{}{name}", " ".repeat(r.depth))
            })
            .collect()
    }

    #[test]
    fn ifs_become_rows_with_depth() {
        let steps = vec![
            act("a"),
            when(vec![act("b")], vec![when(vec![], vec![act("c")])]),
            act("d"),
        ];
        assert_eq!(
            show(&steps),
            [
                "a", "if", " b", "else", " if", " else", "  c", " end", "end", "d"
            ]
        );
    }

    #[test]
    fn steps_move_in_and_out_of_branches_one_row_at_a_time() {
        let mut steps = vec![act("a"), when(vec![act("b")], vec![]), act("c")];
        // a goes down into the Then, then down past b, then into the Otherwise, then out.
        assert!(move_down(&mut steps, 0));
        assert_eq!(show(&steps), ["if", " a", " b", "else", "end", "c"]);
        assert!(move_down(&mut steps, 1));
        assert_eq!(show(&steps), ["if", " b", " a", "else", "end", "c"]);
        assert!(move_down(&mut steps, 2));
        assert_eq!(show(&steps), ["if", " b", "else", " a", "end", "c"]);
        assert!(move_down(&mut steps, 3));
        assert_eq!(show(&steps), ["if", " b", "else", "end", "a", "c"]);
        // c goes up past a, then into the Otherwise, then to the Then, then out on top.
        assert!(move_up(&mut steps, 5));
        assert_eq!(show(&steps), ["if", " b", "else", "end", "c", "a"]);
        assert!(move_up(&mut steps, 4));
        assert_eq!(show(&steps), ["if", " b", "else", " c", "end", "a"]);
        assert!(move_up(&mut steps, 3));
        assert_eq!(show(&steps), ["if", " b", " c", "else", "end", "a"]);
        assert!(move_up(&mut steps, 1));
        assert_eq!(show(&steps), ["b", "if", " c", "else", "end", "a"]);
        assert!(!move_up(&mut steps, 0));
        assert!(!move_down(&mut steps, 5));
        // Otherwise and End rows don't move.
        assert!(!move_up(&mut steps, 3));
    }

    #[test]
    fn duplicating_copies_an_if_with_its_steps() {
        let mut steps = vec![act("a"), when(vec![act("b")], vec![]), act("c")];
        assert_eq!(duplicate(&mut steps, 1), Some(5));
        assert_eq!(
            show(&steps),
            [
                "a", "if", " b", "else", "end", "if", " b", "else", "end", "c"
            ]
        );
        assert_eq!(duplicate(&mut steps, 2), Some(3));
        assert_eq!(show(&steps)[..5], ["a", "if", " b", " b", "else"]);
        assert_eq!(
            duplicate(&mut steps, 4),
            None,
            "an Otherwise row isn't a step"
        );
    }

    #[test]
    fn adding_and_removing_by_row() {
        let mut steps = vec![when(vec![], vec![])];
        add(&mut steps, Some(0), act("yes"));
        add(&mut steps, Some(2), act("no"));
        add(&mut steps, None, act("after"));
        add(&mut steps, Some(99), act("end"));
        assert_eq!(
            show(&steps),
            ["if", " yes", "else", " no", "end", "after", "end"]
        );
        assert_eq!(inside(&steps[0]), 2);
        assert!(
            remove(&mut steps, 2).is_none(),
            "an Otherwise row isn't a step"
        );
        assert_eq!(remove(&mut steps, 3), Some(act("no")));
        assert!(matches!(remove(&mut steps, 0), Some(Step::If { .. })));
        assert_eq!(show(&steps), ["after", "end"]);
    }
}
