use crate::{
  app::ClientId,
  kernel::task::TaskId,
  keymap::KeymapGroup,
  pane::PaneTree,
  proc::{view::ProcView, CopyMode},
  widgets::list::ListState,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Scope {
  Procs,
  Term,
  TermZoom,
}

impl Scope {
  pub fn toggle(&self) -> Self {
    match self {
      Scope::Procs => Scope::Term,
      Scope::Term => Scope::Procs,
      Scope::TermZoom => Scope::Procs,
    }
  }

  pub fn is_zoomed(&self) -> bool {
    match self {
      Scope::Procs => false,
      Scope::Term => false,
      Scope::TermZoom => true,
    }
  }
}

pub struct State {
  pub current_client_id: Option<ClientId>,

  pub scope: Scope,
  pub procs: Vec<ProcView>,
  pub procs_list: ListState,
  /// Layout tree for the terminal area on the right side.
  pub pane_tree: PaneTree,
  pub hide_keymap_window: bool,

  pub quitting: bool,
}

impl State {
  /// Index of the selected process in the procs list (drives the sidebar
  /// highlight and is kept in sync with the focused pane).
  pub fn selected(&self) -> usize {
    self.procs_list.selected()
  }

  /// The process shown in the currently focused pane.
  pub fn get_current_proc(&self) -> Option<&ProcView> {
    let id = self.pane_tree.focused_proc_id()?;
    self.procs.iter().find(|p| p.id() == id)
  }

  /// Mutable access to the process shown in the currently focused pane.
  pub fn get_current_proc_mut(&mut self) -> Option<&mut ProcView> {
    let id = self.pane_tree.focused_proc_id()?;
    self.procs.iter_mut().find(|p| p.id() == id)
  }

  /// Select a process by index in the procs list.
  /// This also updates the focused pane to show that process.
  pub fn select_proc(&mut self, index: usize) {
    self.procs_list.select(index);
    // Get the TaskId first (immutable borrow)
    let task_id = self.procs.get(index).map(|p| p.id());
    // Then get mutable reference for focus()
    if let Some(proc_handle) = self.procs.get_mut(index) {
      proc_handle.focus();
    }
    // Update the pane tree
    if let Some(id) = task_id {
      self.pane_tree.set_focused_proc(id);
    }
  }

  /// Sync procs_list selection to match the focused pane's process.
  /// Called after the focused pane changes (FocusNextPane / FocusPrevPane).
  pub fn sync_list_to_focused_pane(&mut self) {
    if let Some(proc_id) = self.pane_tree.focused_proc_id() {
      if let Some(idx) =
        self.procs.iter().position(|p| p.id() == proc_id)
      {
        self.procs_list.select(idx);
        if let Some(proc) = self.procs.get_mut(idx) {
          proc.focus();
        }
      }
    }
  }

  pub fn get_proc_mut(&mut self, id: TaskId) -> Option<&mut ProcView> {
    self.procs.iter_mut().find(|p| p.id() == id)
  }

  pub fn get_keymap_group(&self) -> KeymapGroup {
    match self.scope {
      Scope::Procs => KeymapGroup::Procs,
      Scope::Term | Scope::TermZoom => match self.get_current_proc() {
        Some(proc) => match proc.copy_mode() {
          CopyMode::None(_) => KeymapGroup::Term,
          CopyMode::Active(_, _, _) => KeymapGroup::Copy,
        },
        None => KeymapGroup::Term,
      },
    }
  }

  pub fn all_procs_down(&self) -> bool {
    self.procs.iter().all(|p| !p.is_up())
  }

  pub fn toggle_keymap_window(&mut self) {
    self.hide_keymap_window = !self.hide_keymap_window;
  }
}
