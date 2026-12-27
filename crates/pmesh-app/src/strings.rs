//! Every text of the interface. Messages about documents and meshes come from the core.

use pmesh_core::SelectMode;

use crate::grab::Lock;

pub const NEW: &str = "New";
pub const OPEN: &str = "Open";
pub const SAVE: &str = "Save";
pub const EXPORT_GLB: &str = "Export GLB";
pub const EXPORT_STL: &str = "Export STL";
pub const UNDO: &str = "Undo";
pub const REDO: &str = "Redo";
pub const VIEW: &str = "View";
pub const FIT_ALL: &str = "Fit all";
pub const FIT_SELECTED: &str = "Fit selection";
pub const PERSPECTIVE: &str = "Perspective";
pub const HELP: &str = "Help";
pub const FEEDBACK: &str = "Feedback";
pub const NO_FEEDBACK: &str = "The feedback form did not load";
pub const RELOAD: &str = "Reload the page to try again.";
pub const CLOSE: &str = "Close";
pub const OBJECT_MODE: &str = "Object Mode";
pub const EDIT_MODE: &str = "Edit Mode";
pub const SELECT: &str = "Select";
pub const ALL: &str = "All";
pub const NONE: &str = "None";
pub const TOOLS: &str = "Tools";
pub const GRAB: &str = "Grab";
pub const EXTRUDE: &str = "Extrude";
pub const DELETE: &str = "Delete faces";
pub const MOVE_OBJECT: &str = "Move object";
pub const CONFIRM: &str = "Confirm";
pub const CANCEL: &str = "Cancel";
pub const OBJECTS: &str = "Objects";
pub const HIDDEN: &str = "hidden";
pub const MESH: &str = "Mesh";
pub const SELECTION: &str = "Selection";
pub const SKIPPED: &str = "Skipped modifiers";
pub const EDITING_BASE: &str = "Edit Mode shows the mesh without its modifiers.";
pub const DISCARD_TITLE: &str = "Discard the changes that are not saved?";
pub const DISCARD: &str = "Discard";
pub const KEEP: &str = "Keep editing";
pub const UNSAVED: &str = "There are changes that are not saved.";
pub const UNTITLED: &str = "Untitled";
pub const NOT_EXPORTED: &str = "Nothing was exported";
pub const EXPORTED_WITHOUT: &str = "Exported, but without these modifiers";
pub const NOT_DONE: &str = "That did not work";
pub const NO_OBJECT: &str = "Select an object first.";
pub const NO_MESH: &str = "This object has no mesh to edit.";
pub const NO_SELECTION: &str = "Select something first.";
pub const TOO_FAR: &str = "The object is too large or too far away to move.";
pub const ABOUT: &str = "pocketmesh is free software under the 0BSD licence. Files stay on your device. \
    Files store lengths in millimetres; Z is up.";
pub const LICENCES: &str = "Licences of the packages it includes";

pub const OBJECT_HINT: &str = "Click: select. Tab: edit. G: move. Drag: turn the view.";
pub const EDIT_HINT: &str =
    "Click: select, with Shift: add. 1, 2, 3: vertex, edge, face. G: grab. E: extrude. X: delete. Tab: done.";
pub const GRAB_HINT: &str =
    "X, Y, Z: lock to an axis. Digits: distance. Click or Enter: confirm. Right click or Esc: cancel.";

pub const HELP_ROWS: [(&str, &str); 13] = [
    ("Turn", "middle drag, Alt + drag or drag; one finger"),
    ("Move the view", "Shift + drag, or right drag; two fingers"),
    ("Zoom", "wheel, or Ctrl + drag; pinch"),
    ("Fit", "Home for everything, . for the selection"),
    ("Edit Mode", "Tab"),
    ("Vertex, edge, face", "1, 2, 3 in Edit Mode"),
    ("Select", "click, Shift + click to add or remove"),
    ("All, none", "A, Alt+A"),
    ("Grab", "G, then X, Y or Z, a distance, Enter"),
    ("Extrude", "E, then like Grab"),
    ("Delete faces", "X or Delete"),
    ("Undo, redo", "Ctrl+Z, Ctrl+Shift+Z"),
    ("Buttons by keyboard", "Shift+Tab"),
];

pub fn select_mode(mode: SelectMode) -> &'static str {
    match mode {
        SelectMode::Vertex => "Vertex",
        SelectMode::Edge => "Edge",
        SelectMode::Face => "Face",
    }
}

pub const AXES: [&str; 3] = ["X", "Y", "Z"];

pub fn lock(lock: Option<Lock>) -> &'static str {
    match lock {
        None => "",
        Some(Lock::Axis(0)) => " along X",
        Some(Lock::Axis(1)) => " along Y",
        Some(Lock::Axis(_)) => " along Z",
        Some(Lock::Normal) => " along the normal",
    }
}

pub fn not_opened(name: &str) -> String {
    format!("\"{name}\" was not opened")
}
