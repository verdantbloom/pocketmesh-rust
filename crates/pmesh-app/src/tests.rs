//! Drives the interface natively: real frames and real input events, but no graphics card.

use std::cell::RefCell;
use std::rc::Rc;

use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, vec2};
use pmesh_core::camera::StandardView;
use pmesh_core::{DVec3, Document, SelectMode};

use crate::app::Dialog;
use crate::{App, Inbox, IncomingFile, Platform};

#[derive(Default)]
struct Log {
    downloads: Vec<(String, Vec<u8>)>,
    copy: String,
    /// How often the feedback form was opened.
    feedback: usize,
    no_feedback: bool,
}

struct FakePlatform(Rc<RefCell<Log>>);

impl Platform for FakePlatform {
    fn choose_file(&self) {}
    fn download(&self, file_name: &str, _mime: &str, content: &[u8]) {
        self.0.borrow_mut().downloads.push((file_name.into(), content.into()));
    }
    fn open_feedback(&self) -> bool {
        let mut log = self.0.borrow_mut();
        log.feedback += 1;
        !log.no_feedback
    }
    fn keep_copy(&self, text: &str, _unsaved: bool) {
        self.0.borrow_mut().copy = text.into();
    }
}

struct Robot {
    ctx: egui::Context,
    app: App<FakePlatform>,
    inbox: Inbox,
    log: Rc<RefCell<Log>>,
    size: egui::Vec2,
    time: f64,
    /// Everything drawn in the last frame, as text.
    shown: String,
    modifiers: Modifiers,
}

impl Robot {
    fn new() -> Self {
        Self::with_size(1280.0, 800.0)
    }

    fn with_size(width: f32, height: f32) -> Self {
        let ctx = egui::Context::default();
        let (inbox, log) = (Inbox::default(), Rc::default());
        let app = App::new(&ctx, FakePlatform(Rc::clone(&log)), inbox.clone());
        let size = vec2(width, height);
        let mut robot =
            Self { ctx, app, inbox, log, size, time: 0.0, shown: String::new(), modifiers: Modifiers::NONE };
        for _ in 0..3 {
            robot.frame(vec![]);
        }
        robot
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.1;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            events: [vec![Event::ModifiersChanged(self.modifiers)], events].concat(),
            ..Default::default()
        };
        let app = &mut self.app;
        let mut output = self.ctx.run_ui(input, |ui| app.ui(ui));
        // Nothing is painted here; egui insists on being told.
        output.textures_delta.clear();
        self.shown = format!("{:?}", output.shapes);
    }

    fn at(&self, name: &str) -> Pos2 {
        let known = || self.app.places.keys().cloned().collect::<Vec<_>>().join(", ");
        self.app.places.get(name).unwrap_or_else(|| panic!("no {name} in {}", known())).center()
    }

    fn vertex(&self, v: usize) -> Pos2 {
        self.point(self.app.display.vertices()[v])
    }

    fn point(&self, p: DVec3) -> Pos2 {
        let at = self.app.viewport.view().project(p).expect("in front of the eye");
        self.app.viewport.rect.min + vec2(at.x as f32, at.y as f32)
    }

    fn hover(&mut self, pos: Pos2) {
        self.frame(vec![Event::PointerMoved(pos)]);
    }

    fn press(&mut self, pos: Pos2, button: PointerButton, pressed: bool) {
        self.frame(vec![Event::PointerButton { pos, button, pressed, modifiers: self.modifiers }]);
    }

    fn click_at(&mut self, pos: Pos2) {
        self.hover(pos);
        self.press(pos, PointerButton::Primary, true);
        self.press(pos, PointerButton::Primary, false);
        self.frame(vec![]);
    }

    fn click(&mut self, name: &str) {
        self.click_at(self.at(name));
    }

    fn drag(&mut self, button: PointerButton, from: Pos2, by: egui::Vec2) {
        self.hover(from);
        self.press(from, button, true);
        self.hover(from + by);
        self.press(from + by, button, false);
        self.frame(vec![]);
    }

    /// Like a browser: a key press, followed by its text if it has one.
    fn events_of(&self, key: Key, text: &str) -> Vec<Event> {
        let modifiers = self.modifiers;
        let event = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
        let text = (!text.is_empty()).then(|| Event::Text(text.into()));
        [Some(event(true)), text, Some(event(false))].into_iter().flatten().collect()
    }

    fn key(&mut self, key: Key) {
        self.frame(self.events_of(key, ""));
        self.frame(vec![]);
    }

    fn chord(&mut self, modifiers: Modifiers, key: Key) {
        self.modifiers = modifiers;
        self.key(key);
        self.modifiers = Modifiers::NONE;
        self.frame(vec![]);
    }

    /// Types single keys one after another, all within one frame.
    fn type_keys(&mut self, text: &str) {
        let key = |c: char| match c {
            '\n' => (Key::Enter, String::new()),
            '-' => (Key::Minus, c.into()),
            '.' => (Key::Period, c.into()),
            _ => (Key::from_name(&c.to_uppercase().to_string()).expect("a key"), c.to_string()),
        };
        let events = text.chars().map(key).flat_map(|(key, text)| self.events_of(key, &text)).collect();
        self.frame(events);
        self.frame(vec![]);
    }

    fn open(&mut self, text: &str) {
        let content = Ok(text.as_bytes().to_vec());
        self.inbox.borrow_mut().push(IncomingFile { name: "f.pmesh".into(), content });
        self.frame(vec![]);
        self.frame(vec![]);
    }

    fn position(&self, v: usize) -> DVec3 {
        self.app.state.doc.meshes()[0].data.positions[v]
    }

    fn volume(&self) -> f64 {
        self.app.display.measures.as_ref().expect("an active object").volume
    }

    fn selected(&self) -> Vec<u32> {
        self.app.state.selection.verts.iter().copied().collect()
    }

    fn notice(&self) -> String {
        match &self.app.dialog {
            Some(Dialog::Notice { title, lines }) => format!("{title}: {}", lines.join(" ")),
            _ => panic!("no notice"),
        }
    }
}

#[test]
fn a_vertex_is_clicked_and_grabbed_by_keyboard() {
    let mut r = Robot::new();
    r.key(Key::Tab);
    assert!(r.app.state.editing);
    let v = r.app.display.vertices().iter().position(|&p| p == DVec3::splat(10.0)).expect("a corner");
    r.click_at(r.vertex(v) + vec2(3.0, -2.0));
    assert_eq!(r.selected(), [v as u32]);
    r.type_keys("gz5\n");
    assert_eq!(r.position(v), DVec3::new(10.0, 10.0, 15.0));
    assert!(r.app.unsaved && r.app.grab.is_none());

    r.chord(Modifiers::COMMAND, Key::Z);
    assert_eq!(r.position(v), DVec3::splat(10.0));
    assert!(!r.app.unsaved);
    assert_eq!(r.selected(), [v as u32]);
    r.chord(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    assert_eq!(r.position(v).z, 15.0);

    r.type_keys("gx-2.5\n");
    assert_eq!(r.position(v), DVec3::new(7.5, 10.0, 15.0));
    r.chord(Modifiers::COMMAND, Key::Y);
    assert_eq!(r.position(v), DVec3::new(7.5, 10.0, 15.0), "nothing to redo after an edit");
}

#[test]
fn a_grab_follows_the_pointer() {
    let mut r = Robot::new();
    r.key(Key::Tab);
    let v = 6;
    let from = r.vertex(v);
    r.click_at(from);
    let before = r.app.state.clone();
    r.type_keys("g");
    let to = from + vec2(60.0, 35.0);
    r.hover(to);
    assert!(r.vertex(v).distance(to) < 0.01, "stays under the pointer");
    r.type_keys("y");
    let p = r.position(v);
    assert!(p.y != 10.0 && (p.x, p.z) == (10.0, 10.0), "{p}");
    // Again frees it.
    r.type_keys("y");
    assert!(r.position(v).x != 10.0);
    r.key(Key::Escape);
    assert_eq!(r.app.state, before);
    assert!(!r.app.history.can_undo());

    // A click confirms and does not select what is under it.
    r.hover(from);
    r.type_keys("gx");
    let to = r.point(DVec3::new(16.0, 10.0, 10.0));
    r.hover(to);
    r.click_at(to);
    assert!(r.app.grab.is_none());
    assert!((r.position(v).x - 16.0).abs() < 1e-3, "{}", r.position(v));
    assert_eq!(r.selected(), [v as u32]);

    r.type_keys("g");
    r.hover(from);
    r.press(from, PointerButton::Secondary, true);
    r.press(from, PointerButton::Secondary, false);
    assert!(r.app.grab.is_none());
    assert!((r.position(v).x - 16.0).abs() < 1e-3);
}

#[test]
fn a_finger_drags_after_pressing_the_button() {
    let mut r = Robot::with_size(390.0, 844.0);
    r.click("Edit Mode");
    r.click("All");
    r.click("Grab");
    r.click("X");
    let middle = r.at("viewport");
    // A finger appears somewhere else; that alone moves nothing.
    r.frame(vec![Event::PointerGone]);
    r.press(middle, PointerButton::Primary, true);
    assert_eq!(r.position(6), DVec3::splat(10.0));
    let shift = r.point(DVec3::X * 4.0) - r.point(DVec3::ZERO);
    r.hover(middle + shift);
    r.press(middle + shift, PointerButton::Primary, false);
    assert!(r.app.grab.is_none());
    assert!(r.position(6).distance(DVec3::new(14.0, 10.0, 10.0)) < 1e-3, "{}", r.position(6));
}

#[test]
fn faces_are_extruded_and_deleted() {
    let mut r = Robot::new();
    r.key(Key::Tab);
    r.key(Key::Num3);
    assert_eq!(r.app.state.mode, SelectMode::Face);
    r.click_at(r.point(DVec3::new(0.0, 0.0, 10.0)));
    assert_eq!(r.app.state.selection.faces.len(), 1);
    r.type_keys("e5\n");
    let m = r.app.display.measures.clone().expect("measures");
    assert_eq!((m.vertices, m.edges, m.faces, m.closed), (12, 20, 10, true));
    assert!((m.volume - 10000.0).abs() < 1e-9);
    // One step back undoes both the extrusion and the move.
    r.click("Undo");
    assert_eq!(r.app.state.doc, Document::default());
    // A cancelled one leaves nothing behind.
    r.type_keys("e7");
    assert!((r.volume() - 10800.0).abs() < 1e-9);
    r.key(Key::Escape);
    assert_eq!(r.app.state.doc, Document::default());

    r.type_keys("x");
    let m = r.app.display.measures.clone().expect("measures");
    assert_eq!((m.faces, m.boundary_edges, m.closed), (5, 4, false));
    assert!(r.app.state.selection.verts.is_empty());
    r.type_keys("e");
    assert_eq!(r.notice(), "That did not work: Select at least one face to extrude.");
    // Keys do nothing behind a message.
    r.type_keys("a");
    assert!(r.app.state.selection.verts.is_empty());
    r.click("Close");
    r.type_keys("g");
    assert!(r.notice().contains("Select something first."));
}

#[test]
fn edges_and_everything_can_be_selected() {
    let mut r = Robot::new();
    r.click("Edit Mode");
    r.click("Edge");
    r.click_at(r.point(DVec3::new(0.0, -10.0, 10.0)));
    assert_eq!((r.selected().len(), r.app.state.selection.edges.len()), (2, 1));
    r.modifiers = Modifiers::SHIFT;
    r.click_at(r.point(DVec3::new(10.0, 0.0, 10.0)));
    r.modifiers = Modifiers::NONE;
    assert_eq!((r.selected().len(), r.app.state.selection.edges.len()), (3, 2));
    r.type_keys("a");
    assert_eq!((r.selected().len(), r.app.state.selection.faces.len()), (8, 6));
    r.chord(Modifiers::ALT, Key::A);
    assert!(r.selected().is_empty());
    r.type_keys("a1");
    r.click_at(r.app.viewport.rect.min + vec2(5.0, 5.0));
    assert!(r.selected().is_empty(), "a click on nothing");
    r.key(Key::Tab);
    assert!(!r.app.state.editing);
}

#[test]
fn objects_move_inside_their_parents() {
    let mut json: serde_json::Value = serde_json::from_str(&Document::default().to_text()).expect("JSON");
    let mut child = json["objects"][0].clone();
    child["id"] = "child".into();
    child["parent"] = "object1".into();
    child["translate"] = serde_json::json!([40, 0, 0]);
    json["objects"][0]["rotate"] = serde_json::json!([0, 0, 90]);
    json["objects"].as_array_mut().expect("a list").push(child);
    json["displayUnit"] = "cm".into();
    let mut r = Robot::new();
    r.open(&json.to_string());
    r.click_at(r.point(DVec3::new(0.0, 40.0, 10.0)));
    assert_eq!(r.app.state.active, Some(1));
    // Typed in centimetres along the world's Y, which is the parent's X.
    r.type_keys("gy2\n");
    assert!(r.app.state.doc.objects()[1].translate.distance(DVec3::new(60.0, 0.0, 0.0)) < 1e-9);
    r.click("object:0");
    assert_eq!(r.app.state.active, Some(0));
    r.chord(Modifiers::ALT, Key::A);
    r.type_keys("g");
    assert!(r.notice().contains("Select an object first."));
}

#[test]
fn files_go_out_and_come_back() {
    let mut r = Robot::new();
    r.key(Key::Tab);
    r.type_keys("agz3\n");
    r.chord(Modifiers::COMMAND, Key::S);
    assert!(!r.app.unsaved);
    r.click("Export GLB");
    r.click("Export STL");
    let downloads = std::mem::take(&mut r.log.borrow_mut().downloads);
    let names: Vec<&str> = downloads.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["Untitled.pmesh", "Untitled.glb", "Untitled.stl"]);
    assert!(downloads[1].1.starts_with(b"glTF"));
    assert_eq!(downloads[2].1.len(), 684);

    let doc = r.app.state.doc.clone();
    r.type_keys("gz1\n");
    let text = String::from_utf8(downloads[0].1.clone()).expect("text");
    r.open(&text);
    assert!(matches!(r.app.dialog, Some(Dialog::Discard(_))));
    r.click("Keep editing");
    assert_ne!(r.app.state.doc, doc);
    r.open(&text);
    r.click("Discard");
    assert_eq!(r.app.state.doc, doc);
    assert!(!r.app.unsaved && !r.app.history.can_undo());
    assert_eq!(r.log.borrow().copy, text);
}

#[test]
fn refused_files_leave_the_document_open() {
    let mut r = Robot::new();
    let before = r.app.state.doc.clone();
    r.open(&before.to_text().replace("\"version\":1", "\"version\":9"));
    assert_eq!(
        r.notice(),
        "\"f.pmesh\" was not opened: This document has version 9, which is newer than this app: it reads version 1."
    );
    r.key(Key::Escape);
    assert!(r.app.dialog.is_none());
    assert_eq!(r.app.state.doc, before);
}

#[test]
fn skipped_modifiers_are_reported() {
    let mut r = Robot::new();
    let mut json: serde_json::Value = serde_json::from_str(&Document::default().to_text()).expect("JSON");
    let mut other = json["objects"][0].clone();
    other["id"] = "object0".into();
    other["visible"] = false.into();
    json["objects"][0]["modifiers"] = serde_json::json!([
        { "id": "m", "type": "array", "enabled": true, "params": { "count": 2, "offset": [30, 0, 0] } },
        { "id": "n", "type": "boolean", "enabled": true, "params": { "op": "union", "operand": "object0" } },
    ]);
    json["objects"].as_array_mut().expect("a list").insert(0, other);
    r.open(&json.to_string());
    r.click("object:1");
    assert!((r.volume() - 16000.0).abs() < 1e-9);
    assert!(r.app.display.issues[0].contains("does not have it yet"));
    r.click("Export GLB");
    assert!(r.notice().starts_with("Exported, but without these modifiers"));
    r.click("Close");
    // Editing shows the mesh itself.
    r.key(Key::Tab);
    assert!((r.volume() - 8000.0).abs() < 1e-9);
}

#[test]
fn the_mouse_turns_moves_and_zooms() {
    let mut r = Robot::new();
    let fitted = r.app.viewport.camera.clone();
    let middle = r.at("viewport");
    r.drag(PointerButton::Middle, middle, vec2(50.0, 20.0));
    let turned = r.app.viewport.camera.clone();
    assert!((turned.yaw - (fitted.yaw - 20.0)).abs() < 1e-6, "{turned:?}");
    assert!((turned.pitch - (fitted.pitch + 8.0)).abs() < 1e-6);
    assert!(turned.target.distance(fitted.target) < 1e-9);

    r.modifiers = Modifiers::SHIFT;
    r.drag(PointerButton::Middle, middle, vec2(50.0, 0.0));
    r.modifiers = Modifiers::NONE;
    let moved = r.app.viewport.camera.clone();
    assert_eq!((moved.yaw, moved.height), (turned.yaw, turned.height));
    assert_ne!(moved.target, turned.target);

    r.hover(middle);
    r.frame(vec![Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, 100.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    }]);
    for _ in 0..10 {
        r.frame(vec![]);
    }
    assert!(r.app.viewport.camera.height < moved.height);
    // None of this selected or changed anything.
    assert_eq!(r.app.state.active, Some(0));
    assert!(!r.app.history.can_undo());

    r.app.viewport.camera.set_view(StandardView::Iso);
    r.key(Key::Home);
    assert_eq!(r.app.viewport.camera, fitted);
}

#[test]
fn shift_tab_reaches_the_buttons_and_escape_comes_back() {
    let mut r = Robot::new();
    r.chord(Modifiers::SHIFT, Key::Tab);
    let focused = |r: &Robot| r.ctx.memory(|m| m.focused());
    assert!(focused(&r).is_some_and(|id| id != crate::viewport::Viewport::id()), "{:?}", focused(&r));
    r.key(Key::Tab);
    assert!(!r.app.state.editing, "Tab goes on to the next button");
    r.key(Key::Escape);
    r.key(Key::Tab);
    assert!(r.app.state.editing);
}

#[test]
fn the_view_keeps_its_size_while_grabbing() {
    for width in [390.0, 700.0, 800.0, 1000.0, 1280.0] {
        let mut r = Robot::with_size(width, 844.0);
        r.click("Edit Mode");
        r.click("All");
        let rect = r.app.viewport.rect;
        r.type_keys("gz-1234.5");
        assert_eq!(r.app.viewport.rect, rect, "grabbing at {width}");
        r.key(Key::Enter);
        assert_eq!(r.app.viewport.rect, rect, "unsaved at {width}");
    }
}

#[test]
fn feedback_opens_the_form_and_can_hide_the_name() {
    let mut r = Robot::new();
    let text = Document::default().to_text().replace("Untitled", "Secret plans");
    r.open(&text);
    assert!(r.shown.contains("Secret plans"));
    r.app.names_hidden = true;
    r.frame(vec![]);
    assert!(!r.shown.contains("Secret plans"));
    r.app.names_hidden = false;
    r.frame(vec![]);
    assert!(r.shown.contains("Secret plans"));
    assert!(!r.app.feedback_state().contains("Secret"), "{}", r.app.feedback_state());

    r.click("Feedback");
    assert_eq!(r.log.borrow().feedback, 1);
    assert!(r.app.dialog.is_none());
    r.log.borrow_mut().no_feedback = true;
    r.click("Feedback");
    assert!(matches!(&r.app.dialog, Some(Dialog::Notice { title, .. }) if title.contains("did not load")));
}

#[test]
fn reported_errors_have_no_names_and_no_pieces_of_the_file() {
    for (message, reported) in [
        ("The result is empty.", "The result is empty."),
        ("Feature \"secret\": the result is empty.", "Feature \"…\": the result is empty."),
        ("\"a \"secret\" name\": not shown", "\"…\": not shown"),
        ("\"x\" must be a list, not \"secret words that are cut...", "\"…\""),
        ("\"x\" must be a list, not \"secret words that are cut…", "\"…\""),
    ] {
        assert_eq!(crate::app::without_quotes(message), reported);
    }
}
