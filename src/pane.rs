use serde::{Deserialize, Serialize};

use crate::{kernel::task::TaskId, term::grid::Rect};

pub type PaneId = u32;

/// Direction of a pane split.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SplitDir {
  /// Vertical divider: left pane | right pane
  Vertical,
  /// Horizontal divider: top pane / bottom pane
  Horizontal,
}

#[derive(Clone, Debug)]
pub enum PaneNode {
  Leaf {
    id: PaneId,
    /// The process shown in this pane (None = empty pane).
    proc_id: Option<TaskId>,
  },
  Split {
    dir: SplitDir,
    /// Fraction of the area given to `first` (0.0–1.0).
    ratio: f32,
    first: Box<PaneNode>,
    second: Box<PaneNode>,
  },
}

impl Default for PaneNode {
  fn default() -> Self {
    PaneNode::Leaf {
      id: u32::MAX,
      proc_id: None,
    }
  }
}

impl PaneNode {
  /// All leaf IDs in left-to-right / top-to-bottom traversal order.
  pub fn leaves(&self) -> Vec<PaneId> {
    match self {
      PaneNode::Leaf { id, .. } => vec![*id],
      PaneNode::Split { first, second, .. } => {
        let mut v = first.leaves();
        v.extend(second.leaves());
        v
      }
    }
  }

  fn proc_id_for(&self, id: PaneId) -> Option<TaskId> {
    match self {
      PaneNode::Leaf { id: lid, proc_id } if *lid == id => *proc_id,
      PaneNode::Leaf { .. } => None,
      PaneNode::Split { first, second, .. } => {
        first.proc_id_for(id).or_else(|| second.proc_id_for(id))
      }
    }
  }

  fn set_proc_id_for(&mut self, id: PaneId, new_proc_id: TaskId) {
    match self {
      PaneNode::Leaf { id: lid, proc_id } if *lid == id => {
        *proc_id = Some(new_proc_id);
      }
      PaneNode::Leaf { .. } => {}
      PaneNode::Split { first, second, .. } => {
        first.set_proc_id_for(id, new_proc_id);
        second.set_proc_id_for(id, new_proc_id);
      }
    }
  }

  fn split_focused(&mut self, focused: PaneId, new_id: PaneId, dir: SplitDir) {
    match self {
      PaneNode::Leaf { id, proc_id } if *id == focused => {
        let cur_proc_id = *proc_id;
        let cur_id = *id;
        let first =
          Box::new(PaneNode::Leaf { id: cur_id, proc_id: cur_proc_id });
        let second =
          Box::new(PaneNode::Leaf { id: new_id, proc_id: cur_proc_id });
        *self = PaneNode::Split { dir, ratio: 0.5, first, second };
      }
      PaneNode::Leaf { .. } => {}
      PaneNode::Split { first, second, .. } => {
        first.split_focused(focused, new_id, dir.clone());
        second.split_focused(focused, new_id, dir);
      }
    }
  }

  /// Returns whether this node or any descendant has the given pane ID.
  fn contains(&self, target: PaneId) -> bool {
    match self {
      PaneNode::Leaf { id, .. } => *id == target,
      PaneNode::Split { first, second, .. } => {
        first.contains(target) || second.contains(target)
      }
    }
  }

  /// Consume `self` and return a new tree with the target leaf removed.
  /// If `target` is directly a leaf child of a Split, the Split is replaced
  /// by the surviving sibling.
  fn without_pane(self, target: PaneId) -> PaneNode {
    match self {
      PaneNode::Leaf { .. } => self,
      PaneNode::Split { dir, ratio, first, second } => {
        if first.contains(target) {
          if matches!(*first, PaneNode::Leaf { .. }) {
            // first IS the target leaf – replace the split with second
            *second
          } else {
            PaneNode::Split {
              dir,
              ratio,
              first: Box::new(first.without_pane(target)),
              second,
            }
          }
        } else if second.contains(target) {
          if matches!(*second, PaneNode::Leaf { .. }) {
            // second IS the target leaf – replace the split with first
            *first
          } else {
            PaneNode::Split {
              dir,
              ratio,
              first,
              second: Box::new(second.without_pane(target)),
            }
          }
        } else {
          PaneNode::Split { dir, ratio, first, second }
        }
      }
    }
  }

  /// Compute the `Rect` for every leaf in this subtree, given `area`.
  pub fn compute_rects(&self, area: Rect) -> Vec<(PaneId, Option<TaskId>, Rect)> {
    match self {
      PaneNode::Leaf { id, proc_id } => vec![(*id, *proc_id, area)],
      PaneNode::Split { dir, ratio, first, second } => {
        let (a, b) = match dir {
          SplitDir::Vertical => {
            let left_w = ((area.width as f32) * ratio).round() as u16;
            area.split_v(left_w)
          }
          SplitDir::Horizontal => {
            let top_h = ((area.height as f32) * ratio).round() as u16;
            area.split_h(top_h)
          }
        };
        let mut rects = first.compute_rects(a);
        rects.extend(second.compute_rects(b));
        rects
      }
    }
  }
}

/// The pane-split layout tree for the terminal area.
pub struct PaneTree {
  pub root: PaneNode,
  pub focused: PaneId,
  next_id: PaneId,
}

impl PaneTree {
  pub fn new(initial_proc_id: Option<TaskId>) -> Self {
    Self {
      root: PaneNode::Leaf { id: 0, proc_id: initial_proc_id },
      focused: 0,
      next_id: 1,
    }
  }

  /// The TaskId of the process shown in the currently focused pane.
  pub fn focused_proc_id(&self) -> Option<TaskId> {
    self.root.proc_id_for(self.focused)
  }

  /// Update which process is displayed in the currently focused pane.
  pub fn set_focused_proc(&mut self, proc_id: TaskId) {
    let focused = self.focused;
    self.root.set_proc_id_for(focused, proc_id);
  }

  /// Split the focused pane in `dir`. The new pane (second child) gets focus
  /// and initially shows the same process as the original pane.
  pub fn split(&mut self, dir: SplitDir) {
    let new_id = self.next_id;
    self.next_id += 1;
    self.root.split_focused(self.focused, new_id, dir);
    self.focused = new_id;
  }

  /// Close the focused pane (no-op if it is the only pane).
  /// Focus moves to the adjacent pane (the one before it in traversal order,
  /// or the one after if there is no previous one).
  pub fn close_focused(&mut self) {
    if matches!(self.root, PaneNode::Leaf { .. }) {
      return;
    }
    let leaves = self.root.leaves();
    let pos = leaves.iter().position(|&id| id == self.focused);
    let next_focused = pos
      .and_then(|p| {
        if p > 0 {
          leaves.get(p - 1)
        } else {
          leaves.get(p + 1)
        }
      })
      .copied();

    let focused = self.focused;
    let old_root = std::mem::take(&mut self.root);
    self.root = old_root.without_pane(focused);

    if let Some(new_focused) = next_focused {
      self.focused = new_focused;
    }
  }

  /// Move focus to the next pane in traversal order (wraps around).
  pub fn focus_next(&mut self) {
    let leaves = self.root.leaves();
    if leaves.len() <= 1 {
      return;
    }
    let pos = leaves.iter().position(|&id| id == self.focused).unwrap_or(0);
    self.focused = leaves[(pos + 1) % leaves.len()];
  }

  /// Move focus to the previous pane in traversal order (wraps around).
  pub fn focus_prev(&mut self) {
    let leaves = self.root.leaves();
    if leaves.len() <= 1 {
      return;
    }
    let pos = leaves.iter().position(|&id| id == self.focused).unwrap_or(0);
    let prev = if pos == 0 { leaves.len() - 1 } else { pos - 1 };
    self.focused = leaves[prev];
  }

  /// Number of visible panes.
  pub fn pane_count(&self) -> usize {
    self.root.leaves().len()
  }

  /// Compute (pane_id, proc_id, outer_rect) for every pane in the tree.
  /// `area` should be the full outer rect for the terminal section (borders
  /// of individual panes are drawn inside each rect).
  pub fn compute_pane_rects(
    &self,
    area: Rect,
  ) -> Vec<(PaneId, Option<TaskId>, Rect)> {
    self.root.compute_rects(area)
  }
}

// ── Layout config ──────────────────────────────────────────────────────────

/// Declarative pane layout, as loaded from YAML/CLI.
///
/// YAML examples:
/// ```yaml
/// # Single proc (no split)
/// layout:
///   proc: server
///
/// # Vertical split (side by side)
/// layout:
///   split: vertical
///   panes:
///     - proc: server
///     - proc: db
///
/// # Nested splits
/// layout:
///   split: horizontal
///   panes:
///     - proc: server
///     - split: vertical
///       panes:
///         - proc: db
///         - proc: logs
/// ```
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub enum LayoutConfig {
  Proc { proc: String },
  Split(LayoutSplit),
}

#[derive(Clone, Debug, Deserialize)]
pub struct LayoutSplit {
  pub split: SplitDir,
  #[serde(default = "default_ratio")]
  pub ratio: f32,
  pub panes: Vec<LayoutConfig>,
}

fn default_ratio() -> f32 {
  0.5
}

impl LayoutConfig {
  /// Convert the layout config into a `PaneTree`, resolving proc names to
  /// `TaskId`s by searching `proc_views`.
  pub fn to_pane_tree(
    &self,
    proc_views: &[crate::proc::view::ProcView],
  ) -> Option<PaneTree> {
    let mut next_id: PaneId = 0;
    let root = self.to_pane_node(proc_views, &mut next_id);
    let first_leaf = root.leaves().into_iter().next()?;
    Some(PaneTree { root, focused: first_leaf, next_id })
  }

  fn to_pane_node(
    &self,
    proc_views: &[crate::proc::view::ProcView],
    next_id: &mut PaneId,
  ) -> PaneNode {
    match self {
      LayoutConfig::Proc { proc: name } => {
        let id = *next_id;
        *next_id += 1;
        let proc_id =
          proc_views.iter().find(|p| p.name() == name).map(|p| p.id());
        PaneNode::Leaf { id, proc_id }
      }
      LayoutConfig::Split(split) => {
        if split.panes.is_empty() {
          let id = *next_id;
          *next_id += 1;
          return PaneNode::Leaf { id, proc_id: None };
        }
        let mut iter = split.panes.iter();
        let first = iter.next().unwrap().to_pane_node(proc_views, next_id);
        iter.fold(first, |acc, cfg| {
          let second = cfg.to_pane_node(proc_views, next_id);
          PaneNode::Split {
            dir: split.split.clone(),
            ratio: split.ratio,
            first: Box::new(acc),
            second: Box::new(second),
          }
        })
      }
    }
  }
}
