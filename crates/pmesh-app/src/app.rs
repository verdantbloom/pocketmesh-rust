use std::collections::BTreeMap;
use std::sync::Arc;

use egui::{CentralPanel, Event, Key, Modifiers, Panel, PointerButton, Pos2, Rect, ScrollArea, Ui};
use pmesh_core::io::{glb, stl};
use pmesh_core::measure::Bounds;
use pmesh_core::undo::{History, Snapshot};
use pmesh_core::{DVec3, Document, SelectMode, Selection, ops};
use serde_json::{Value, json};

use crate::display::{Cache, Display};
use crate::grab::{Grab, Lock, Subject};
use crate::theme::{Palette, palette};
use crate::viewport::Viewport;
use crate::{Inbox, IncomingFile, Platform, strings, theme};

/// Below this width the side panels go under the view instead of beside it.
const NARROW: f32 = 760.0;

pub(crate) enum Dialog {
    Notice {
        title: String,
        lines: Vec<String>,
    },
    /// Asks before this document replaces one with unsaved changes.
    Discard(Box<Document>),
    Help,
}

/// Everything that undo brings back.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub doc: Document,
    /// Position of the selected object.
    pub active: Option<usize>,
    /// Whether the mesh of the active object is being edited.
    pub editing: bool,
    pub mode: SelectMode,
    /// Elements of the mesh being edited. Empty in Object Mode.
    pub selection: Selection,
}

impl State {
    fn new(doc: Document) -> Self {
        let active = (0..doc.objects().len()).find(|&i| doc.mesh_of(i).is_some());
        Self { doc, active, editing: false, mode: SelectMode::Vertex, selection: Selection::default() }
    }

    /// Position of the mesh being edited.
    fn edited(&self) -> Option<usize> {
        self.doc.objects()[self.active.filter(|_| self.editing)?].mesh
    }
}

impl Snapshot for State {
    fn bytes_beyond(&self, newer: &Self) -> usize {
        let s = &self.selection;
        self.doc.bytes_beyond(&newer.doc) + 8 * (s.verts.len() + s.edges.len() + s.faces.len())
    }
}

/// The whole app.
pub struct App<P> {
    pub(crate) platform: P,
    inbox: Inbox,
    pub(crate) state: State,
    pub(crate) history: History<State>,
    /// The document as last opened or saved.
    saved: Document,
    pub(crate) unsaved: bool,
    pub(crate) grab: Option<Grab>,
    pub(crate) viewport: Viewport,
    pub(crate) display: Arc<Display>,
    /// The state and colours that `display` shows.
    shown: Option<(State, Palette)>,
    cache: Cache,
    pub(crate) dialog: Option<Dialog>,
    /// Leaves the document name out, for the picture in a feedback report.
    pub names_hidden: bool,
    /// Where things were drawn in the last frame, for tests.
    pub(crate) places: BTreeMap<String, Rect>,
}

impl<P: Platform> App<P> {
    pub fn new(ctx: &egui::Context, platform: P, inbox: Inbox) -> Self {
        theme::install(ctx);
        let doc = Document::default();
        let mut app = Self {
            platform,
            inbox,
            state: State::new(doc.clone()),
            history: History::default(),
            saved: doc.clone(),
            unsaved: false,
            grab: None,
            viewport: Viewport::default(),
            display: Arc::default(),
            shown: None,
            cache: Cache::default(),
            dialog: None,
            names_hidden: false,
            places: BTreeMap::new(),
        };
        app.open(doc);
        app
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        self.places.clear();
        for file in self.inbox.take() {
            self.receive(file);
        }
        self.keyboard_focus(ui);
        self.events(ui);

        Panel::top("bar").show(ui, |ui| self.top_bar(ui));
        // Always as high, because a view that changes its size would move the model under the pointer.
        let narrow = ui.available_width() < NARROW;
        let rows = if narrow { 3.0 } else { 1.0 };
        let row = ui.spacing().interact_size.y.max(24.0) + ui.spacing().item_spacing.y;
        Panel::bottom("status").exact_size(rows * row + 4.0).show(ui, |ui| self.status(ui, narrow));
        if narrow {
            Panel::bottom("sheet").exact_size(ui.available_height() * 0.36).show(ui, |ui| {
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    self.tools(ui);
                    ui.separator();
                    self.info(ui);
                });
            });
        } else {
            Panel::left("tools").resizable(false).default_size(124.0).show(ui, |ui| self.tools(ui));
            Panel::right("info").resizable(true).default_size(250.0).show(ui, |ui| {
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.info(ui));
            });
        }
        CentralPanel::no_frame().show(ui, |ui| {
            let colours = palette(ui.theme());
            self.refresh(&colours);
            let clicked = self.viewport.show(ui, &self.display, &colours, self.grab.is_some());
            self.places.insert("viewport".into(), self.viewport.rect);
            if let Some(at) = clicked.filter(|_| self.dialog.is_none()) {
                self.click(at, ui.input(|i| i.modifiers.shift));
                ui.request_repaint();
            }
        });
        self.dialogs(ui);
    }

    /// Works the display out again when something in it changed.
    fn refresh(&mut self, colours: &Palette) {
        let current = |(state, c): &(State, Palette)| *c == *colours && same_state(state, &self.state);
        if !self.shown.as_ref().is_some_and(current) {
            self.display = Arc::new(Display::new(&self.state, &mut self.cache, colours));
            self.shown = Some((self.state.clone(), *colours));
        }
    }

    // ------------------------------------------------------------------------------------------- input

    /// Gives the focus to the view when nothing else has it, so that Tab reaches the app.
    fn keyboard_focus(&self, ui: &Ui) {
        ui.memory_mut(|m| {
            if self.dialog.is_some() {
                m.surrender_focus(Viewport::id());
            } else if m.focused().is_none() || self.grab.is_some() {
                m.request_focus(Viewport::id());
            }
        });
    }

    /// Goes through the events one by one, because several keys may come in one frame.
    fn events(&mut self, ui: &Ui) {
        let on_button = ui.memory(|m| m.focused()).is_some_and(|id| id != Viewport::id());
        let pointer = ui.input(|i| i.pointer.latest_pos()).filter(|&p| self.viewport.rect.contains(p));
        for event in ui.input(|i| i.events.clone()) {
            if self.dialog.is_some() {
                return;
            }
            if self.grab.is_some() {
                self.grab_event(&event);
            } else if let Event::Key { key, pressed: true, repeat, modifiers, .. } = event {
                if key == Key::Tab && (on_button || modifiers.shift) {
                    if !on_button {
                        ui.memory_mut(|m| m.move_focus(egui::FocusDirection::Previous));
                    }
                } else if on_button && key == Key::Escape {
                    ui.memory_mut(|m| m.request_focus(Viewport::id()));
                } else {
                    self.shortcut(key, modifiers, repeat, pointer);
                }
            }
        }
    }

    fn shortcut(&mut self, key: Key, modifiers: Modifiers, repeat: bool, pointer: Option<Pos2>) {
        if modifiers.command {
            match key {
                Key::Z if modifiers.shift => self.redo(),
                Key::Z => self.undo(),
                Key::Y => self.redo(),
                Key::S if !repeat => self.save(),
                Key::O if !repeat => self.platform.choose_file(),
                _ => {}
            }
            return;
        }
        if repeat {
            return;
        }
        let editing = self.state.editing;
        match key {
            Key::A if modifiers.alt => self.select_all(false),
            _ if modifiers.alt || modifiers.shift => {}
            Key::Tab => self.toggle_editing(),
            Key::A => self.select_all(true),
            Key::G => self.start_grab(pointer),
            Key::Home => self.fit_all(),
            Key::Period => self.fit_selection(),
            Key::Num1 if editing => self.set_mode(SelectMode::Vertex),
            Key::Num2 if editing => self.set_mode(SelectMode::Edge),
            Key::Num3 if editing => self.set_mode(SelectMode::Face),
            Key::E if editing => self.start_extrude(pointer),
            Key::X | Key::Delete if editing => self.delete(),
            _ => {}
        }
    }

    fn grab_event(&mut self, event: &Event) {
        let Some(grab) = &mut self.grab else { return };
        match event {
            Event::PointerMoved(at) => grab.moved(*at, self.viewport.rect.contains(*at)),
            Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, modifiers }
                if self.viewport.rect.contains(*pos) && !modifiers.alt =>
            {
                grab.press(*pos);
            }
            Event::PointerButton { button: PointerButton::Primary, pressed: false, .. } => {
                if grab.release() {
                    return self.finish_grab(true);
                }
            }
            Event::PointerButton { button: PointerButton::Secondary, pressed: true, .. } => {
                return self.finish_grab(false);
            }
            Event::Text(text) => text.chars().for_each(|c| grab.typed.push(c)),
            Event::Key { key: Key::Backspace, pressed: true, .. } => grab.typed.erase(),
            Event::Key { key, pressed: true, repeat: false, .. } => match key {
                Key::X => grab.toggle(0),
                Key::Y => grab.toggle(1),
                Key::Z => grab.toggle(2),
                Key::Enter => return self.finish_grab(true),
                Key::Escape => return self.finish_grab(false),
                _ => return,
            },
            _ => return,
        }
        self.update_grab();
    }

    fn click(&mut self, at: Pos2, extend: bool) {
        let (view, at) = (self.viewport.view(), self.viewport.inside(at));
        if self.state.editing {
            let hit = self.display.pick(&view, at, &self.state);
            let Some(mesh) = self.state.active.and_then(|i| self.state.doc.mesh_of(i)) else { return };
            self.state.selection.click(mesh, hit, extend);
        } else {
            self.state.active = self.display.pick_object(&view, at);
        }
    }

    // ----------------------------------------------------------------------------------------- actions

    pub(crate) fn notice(&mut self, title: &str, line: impl Into<String>) {
        self.dialog = Some(Dialog::Notice { title: title.into(), lines: vec![line.into()] });
    }

    pub(crate) fn toggle_editing(&mut self) {
        if self.state.editing {
            self.state.editing = false;
            self.state.selection = Selection::default();
            return;
        }
        match self.state.active {
            None => self.notice(strings::NOT_DONE, strings::NO_OBJECT),
            Some(i) if self.state.doc.mesh_of(i).is_none() => {
                self.notice(strings::NOT_DONE, strings::NO_MESH);
            }
            Some(_) => self.state.editing = true,
        }
    }

    pub(crate) fn set_mode(&mut self, mode: SelectMode) {
        self.state.mode = mode;
        if let Some(m) = self.state.edited() {
            self.state.selection.flush(&self.state.doc.meshes()[m].data, mode);
        }
    }

    pub(crate) fn select_all(&mut self, on: bool) {
        match self.state.edited() {
            Some(m) if on => {
                self.state.selection = Selection::all(&self.state.doc.meshes()[m].data, self.state.mode);
            }
            Some(_) => self.state.selection = Selection::default(),
            None if on => {
                self.state.active = self.state.active.or_else(|| State::new(self.state.doc.clone()).active)
            }
            None => self.state.active = None,
        }
    }

    pub(crate) fn select_object(&mut self, object: usize) {
        if self.state.active != Some(object) {
            self.state.editing = false;
            self.state.selection = Selection::default();
            self.state.active = Some(object);
        }
    }

    pub(crate) fn fit_all(&mut self) {
        self.viewport.fit = self.display.bounds;
    }

    pub(crate) fn fit_selection(&mut self) {
        self.viewport.fit = self.display.selected_bounds(&self.state).or(self.display.bounds);
    }

    /// Moves the selected elements, or in Object Mode the selected object.
    pub(crate) fn start_grab(&mut self, pointer: Option<Pos2>) {
        let label = if self.state.editing { strings::GRAB } else { strings::MOVE_OBJECT };
        self.begin(label, self.state.clone(), self.state.clone(), None, pointer);
    }

    /// Extrudes the selected faces and starts moving them along their normal.
    pub(crate) fn start_extrude(&mut self, pointer: Option<Pos2>) {
        let Some(m) = self.state.edited() else { return };
        match ops::extrude(&self.state.doc.meshes()[m].data, &self.state.selection.faces) {
            Ok(e) => {
                let mut base = self.state.clone();
                base.selection = Selection::of_faces(&e.mesh, e.faces);
                base.doc.set_mesh(m, e.mesh);
                self.begin(strings::EXTRUDE, self.state.clone(), base, Some(e.normal), pointer);
            }
            Err(e) => self.notice(strings::NOT_DONE, e),
        }
    }

    fn begin(
        &mut self,
        label: &'static str,
        before: State,
        base: State,
        normal: Option<DVec3>,
        pointer: Option<Pos2>,
    ) {
        let Some(object) = base.active else {
            return self.notice(strings::NOT_DONE, strings::NO_OBJECT);
        };
        let matrices = base.doc.world_matrices();
        let (subject, space, pivot) = if let Some(mesh) = base.edited() {
            let positions = &base.doc.meshes()[mesh].data.positions;
            let selected = &base.selection.verts;
            if selected.is_empty() {
                return self.notice(strings::NOT_DONE, strings::NO_SELECTION);
            }
            let sum: DVec3 = selected.iter().map(|&v| positions[v as usize]).sum();
            let pivot = matrices[object].transform_point3(sum / selected.len() as f64);
            (Subject::Elements { mesh }, matrices[object], pivot)
        } else {
            let parent = base.doc.objects()[object].parent.map(|p| matrices[p]).unwrap_or_default();
            (Subject::Object(object), parent, matrices[object].w_axis.truncate())
        };
        let to_local = space.inverse();
        if !(to_local.is_finite() && pivot.is_finite()) {
            return self.notice(strings::NOT_DONE, strings::TOO_FAR);
        }
        let mut grab = Grab::new(label, subject, before, base, pointer);
        // The inverse transpose keeps the right angle under any scale. Adding zero turns -0 into 0.
        grab.normal = normal.map(|n| to_local.transpose().transform_vector3(n).normalize_or(n) + DVec3::ZERO);
        grab.lock = grab.normal.map(|_| Lock::Normal);
        grab.to_local = to_local;
        grab.pivot = pivot;
        self.grab = Some(grab);
        self.update_grab();
    }

    /// The distance of the active move in world space.
    pub(crate) fn distance(&self) -> Option<DVec3> {
        let (_, unit) = self.state.doc.unit();
        Some(self.grab.as_ref()?.delta(&self.viewport.camera, self.viewport.rect, unit))
    }

    /// Applies the distance to the state from the start of the move.
    pub(crate) fn update_grab(&mut self) {
        let Some((grab, delta)) = self.grab.as_ref().zip(self.distance()) else { return };
        let mut state = grab.base.clone();
        let by = grab.to_local.transform_vector3(delta);
        let moved = if by == DVec3::ZERO {
            Ok(())
        } else {
            match grab.subject {
                Subject::Elements { mesh } => {
                    let data = &state.doc.meshes()[mesh].data;
                    ops::translate(data, &state.selection.verts, by)
                        .map(|data| state.doc.set_mesh(mesh, data))
                }
                Subject::Object(i) => {
                    let to = state.doc.objects()[i].translate + by;
                    state.doc.set_translate(i, to)
                }
            }
        };
        match moved {
            Ok(()) => self.state = state,
            Err(e) => {
                self.finish_grab(false);
                self.notice(strings::NOT_DONE, e);
            }
        }
    }

    pub(crate) fn finish_grab(&mut self, confirm: bool) {
        let Some(grab) = self.grab.take() else { return };
        if confirm {
            self.record(grab.label, grab.before);
        } else {
            self.state = grab.before;
        }
    }

    pub(crate) fn delete(&mut self) {
        let Some(m) = self.state.edited() else { return };
        let mesh = &self.state.doc.meshes()[m].data;
        let faces = self.state.selection.faces_to_delete(mesh, self.state.mode);
        match ops::delete_faces(mesh, &faces) {
            Ok(mesh) => {
                let before = self.state.clone();
                self.state.doc.set_mesh(m, mesh);
                self.state.selection = Selection::default();
                self.record(strings::DELETE, before);
            }
            Err(e) => self.notice(strings::NOT_DONE, e),
        }
    }

    /// Makes an undo step out of a change, if there was one.
    fn record(&mut self, label: &'static str, before: State) {
        if before.doc != self.state.doc {
            self.history.record(label, before, &self.state);
            self.changed();
        }
    }

    pub(crate) fn undo(&mut self) {
        if self.history.undo(&mut self.state).is_some() {
            self.changed();
        }
    }

    pub(crate) fn redo(&mut self) {
        if self.history.redo(&mut self.state).is_some() {
            self.changed();
        }
    }

    fn changed(&mut self) {
        self.unsaved = self.state.doc != self.saved;
        self.platform.keep_copy(&self.state.doc.to_text(), self.unsaved);
    }

    // ------------------------------------------------------------------------------------------- files

    /// Takes a file that was picked or dropped. When it is refused, the open document stays.
    fn receive(&mut self, file: IncomingFile) {
        self.finish_grab(false);
        let parsed = file
            .content
            .and_then(|bytes| String::from_utf8(bytes).map_err(|_| "The file is not UTF-8 text.".into()))
            .map_err(|e| vec![e])
            .and_then(|text| Document::parse(&text));
        match parsed {
            Ok(doc) => self.request_open(doc),
            Err(lines) => {
                self.dialog = Some(Dialog::Notice { title: strings::not_opened(&file.name), lines });
            }
        }
    }

    /// Opens a document, after asking when that would lose changes.
    pub(crate) fn request_open(&mut self, doc: Document) {
        if self.unsaved {
            self.dialog = Some(Dialog::Discard(Box::new(doc)));
        } else {
            self.open(doc);
        }
    }

    pub(crate) fn open(&mut self, doc: Document) {
        self.saved = doc.clone();
        self.state = State::new(doc);
        self.history = History::default();
        self.cache = Cache::default();
        self.viewport.fit = Bounds::of(self.state.doc.scene().mesh.positions.iter().copied());
        self.changed();
    }

    fn file_name(&self, extension: &str) -> String {
        // Characters that some file systems refuse become underscores.
        let clean = |c: char| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { '_' } else { c };
        let name: String = self.state.doc.name().trim().chars().map(clean).collect();
        format!("{}.{extension}", if name.is_empty() { strings::UNTITLED } else { &name })
    }

    pub(crate) fn save(&mut self) {
        let text = self.state.doc.to_text();
        self.platform.download(&self.file_name("pmesh"), "application/json", text.as_bytes());
        self.saved = self.state.doc.clone();
        self.changed();
    }

    pub(crate) fn export_glb(&mut self) {
        let file = glb::write(&self.state.doc).map(|glb| (glb.bytes, glb.issues));
        self.export("glb", "model/gltf-binary", file);
    }

    pub(crate) fn export_stl(&mut self) {
        let scene = self.state.doc.scene();
        self.export("stl", "model/stl", stl::write(&scene.mesh).map(|bytes| (bytes, scene.issues)));
    }

    fn export(&mut self, extension: &str, mime: &str, file: Result<(Vec<u8>, Vec<String>), String>) {
        match file {
            Ok((bytes, issues)) => {
                self.platform.download(&self.file_name(extension), mime, &bytes);
                if !issues.is_empty() {
                    let title = strings::EXPORTED_WITHOUT.into();
                    self.dialog = Some(Dialog::Notice { title, lines: issues });
                }
            }
            Err(e) => self.notice(strings::NOT_EXPORTED, e),
        }
    }

    // ------------------------------------------------------------------------------------------- tests

    /// Colour in the middle of the view in the last frame. Asks for it at the first call.
    pub fn probe(&self) -> Option<[u8; 4]> {
        let mut renderer = self.viewport.renderer.lock();
        renderer.probe = renderer.pixel.is_none();
        renderer.pixel
    }

    pub fn differs_from_background(&self, pixel: [u8; 4], theme: egui::Theme) -> bool {
        // A little more than dithering changes.
        pixel.iter().zip(palette(theme).background.to_array()).any(|(a, b)| a.abs_diff(b) > 4)
    }

    /// What a feedback report says about the app, as JSON. Reports are public: no names, and nothing out of the
    /// document but counts.
    pub fn feedback_state(&self) -> String {
        json!({
            "renderer": "egui, WebGL2",
            "objects": self.state.doc.objects().len(),
            "triangles": self.display.corners.len() / 3,
            "errors": self.display.issues.iter().map(|m| without_quotes(m)).collect::<Vec<_>>(),
        })
        .to_string()
    }

    /// The state as JSON, for tests that drive the app from outside.
    pub fn snapshot(&self) -> String {
        let camera = &self.viewport.camera;
        let mut places: BTreeMap<String, [f32; 4]> = self
            .places
            .iter()
            .map(|(name, r)| (name.clone(), [r.min.x, r.min.y, r.width(), r.height()]))
            .collect();
        // Small meshes also tell where their vertices are on the screen.
        let vertices = self.display.vertices();
        for (v, &p) in vertices.iter().enumerate().take(64) {
            if let Some(at) = self.viewport.view().project(p) {
                let min = self.viewport.rect.min;
                places.insert(format!("vertex:{v}"), [min.x + at.x as f32, min.y + at.y as f32, 0.0, 0.0]);
            }
        }
        let s = &self.state;
        let measures = self.display.measures.as_ref().map(|m| {
            json!({
                "vertices": m.vertices, "edges": m.edges, "faces": m.faces, "closed": m.closed,
                "volume": m.volume,
            })
        });
        json!({
            "document": s.doc.to_text(),
            "unsaved": self.unsaved,
            "editing": s.editing,
            "mode": strings::select_mode(s.mode),
            "active": s.active,
            "selection": { "verts": s.selection.verts, "edges": s.selection.edges, "faces": s.selection.faces },
            "grab": self.grab.as_ref().map(|g| format!("{}{}", g.label, strings::lock(g.lock))),
            "distance": self.distance().map(|d| d.to_array()),
            "measures": measures,
            "issues": self.display.issues,
            "dialog": match &self.dialog {
                None => Value::Null,
                Some(Dialog::Notice { title, lines }) => json!({ "title": title, "lines": lines }),
                Some(Dialog::Discard(_)) => json!({ "title": strings::DISCARD_TITLE }),
                Some(Dialog::Help) => json!({ "title": strings::HELP }),
            },
            "camera": {
                "target": camera.target.to_array(), "yaw": camera.yaw, "pitch": camera.pitch,
                "height": camera.height,
            },
            "places": places,
        })
        .to_string()
    }
}

/// Whether two states look the same. Compares the meshes by address, which is quick and errs on the safe side.
fn same_state(a: &State, b: &State) -> bool {
    a.active == b.active
        && a.editing == b.editing
        && a.mode == b.mode
        && a.selection == b.selection
        && a.doc.is_same(&b.doc)
}

/// Messages quote names and pieces of the file, long ones cut short with dots. Leaves out everything from the first
/// quote to the last, since a name may have quotes in it.
pub(crate) fn without_quotes(message: &str) -> String {
    let end = ["\"", "...", "…"].iter().filter_map(|&mark| Some(message.rfind(mark)? + mark.len())).max();
    match (message.find('"'), end) {
        (Some(start), Some(end)) if start < end => format!("{}\"…\"{}", &message[..start], &message[end..]),
        _ => message.into(),
    }
}
