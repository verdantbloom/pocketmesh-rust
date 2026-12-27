//! What each part of the window shows.

use egui::{Button, Grid, Id, Label, Modal, Response, RichText, Ui};
use pmesh_core::camera::StandardView;
use pmesh_core::{DVec3, Document, SelectMode};

use crate::app::Dialog;
use crate::{App, Platform, strings, theme};

const LICENCES_PAGE: &str = "licences.html";

/// At most three decimals, without trailing zeros; very large and small values in powers of ten.
fn show_number(x: f64) -> String {
    if x != 0.0 && !(1e-3..1e9).contains(&x.abs()) {
        return format!("{x:.4e}");
    }
    let text = format!("{x:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Hides rounding noise such as -7.1e-15 in a coordinate.
fn show_length(mm: f64, unit: f64) -> String {
    show_number(if mm.abs() < 1e-9 { 0.0 } else { mm / unit })
}

impl<P: Platform> App<P> {
    /// Remembers where a widget is, for tests.
    fn note(&mut self, name: impl Into<String>, response: &Response) {
        self.places.insert(name.into(), response.rect);
    }

    fn button(&mut self, ui: &mut Ui, text: &str) -> bool {
        self.button_if(ui, true, text)
    }

    fn button_if(&mut self, ui: &mut Ui, enabled: bool, text: &str) -> bool {
        let response = ui.add_enabled(enabled, Button::new(text));
        self.note(text, &response);
        response.clicked()
    }

    fn choice(&mut self, ui: &mut Ui, on: bool, text: &str) -> bool {
        let response = ui.selectable_label(on, text);
        self.note(text, &response);
        response.clicked()
    }

    pub(crate) fn top_bar(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        // A tool in progress has to end before anything else.
        ui.add_enabled_ui(self.grab.is_none(), |ui| {
            ui.horizontal_wrapped(|ui| {
                if self.button(ui, strings::NEW) {
                    self.request_open(Document::default());
                }
                if self.button(ui, strings::OPEN) {
                    self.platform.choose_file();
                }
                if self.button(ui, strings::SAVE) {
                    self.save();
                }
                if self.button(ui, strings::EXPORT_GLB) {
                    self.export_glb();
                }
                if self.button(ui, strings::EXPORT_STL) {
                    self.export_stl();
                }
                ui.separator();
                if self.button_if(ui, self.history.can_undo(), strings::UNDO) {
                    self.undo();
                }
                if self.button_if(ui, self.history.can_redo(), strings::REDO) {
                    self.redo();
                }
                ui.separator();
                let menu = ui.menu_button(strings::VIEW, |ui| {
                    if ui.button(strings::FIT_ALL).clicked() {
                        self.fit_all();
                        ui.close();
                    }
                    if ui.button(strings::FIT_SELECTED).clicked() {
                        self.fit_selection();
                        ui.close();
                    }
                    ui.separator();
                    for view in StandardView::ALL {
                        let response = ui.button(view.name());
                        self.note(format!("view:{}", view.name()), &response);
                        if response.clicked() {
                            self.viewport.camera.set_view(view);
                            ui.close();
                        }
                    }
                });
                self.note(strings::VIEW, &menu.response);
                ui.checkbox(&mut self.viewport.camera.perspective, strings::PERSPECTIVE);
                ui.separator();
                if self.button(ui, strings::HELP) {
                    self.dialog = Some(Dialog::Help);
                }
                if self.button(ui, strings::FEEDBACK) && !self.platform.open_feedback() {
                    self.notice(strings::NO_FEEDBACK, strings::RELOAD);
                }
                let name = self.state.doc.name();
                let name = match name {
                    _ if self.names_hidden => "",
                    "" => strings::UNTITLED,
                    name => name,
                };
                // Takes the same space either way, so that nothing moves.
                let label = ui.label(format!("{name}{}", if self.unsaved { "*" } else { " " }));
                self.note("name", &label);
                if self.unsaved {
                    label.on_hover_text(strings::UNSAVED);
                }
            });
        });
        ui.add_space(4.0);
    }

    pub(crate) fn tools(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.add_enabled_ui(self.grab.is_none(), |ui| {
            let editing = self.state.editing;
            // Clicking the mode that is on already changes nothing.
            if self.choice(ui, !editing, strings::OBJECT_MODE) && editing
                || self.choice(ui, editing, strings::EDIT_MODE) && !editing
            {
                self.toggle_editing();
            }
            ui.separator();
            ui.label(strings::SELECT);
            if self.state.editing {
                ui.horizontal_wrapped(|ui| {
                    for mode in [SelectMode::Vertex, SelectMode::Edge, SelectMode::Face] {
                        if self.choice(ui, self.state.mode == mode, strings::select_mode(mode)) {
                            self.set_mode(mode);
                        }
                    }
                });
            }
            ui.horizontal_wrapped(|ui| {
                if self.button(ui, strings::ALL) {
                    self.select_all(true);
                }
                if self.button(ui, strings::NONE) {
                    self.select_all(false);
                }
            });
            ui.separator();
            ui.label(strings::TOOLS);
            ui.horizontal_wrapped(|ui| {
                if self.button(ui, strings::GRAB) {
                    self.start_grab(None);
                }
                if self.state.editing {
                    if self.button(ui, strings::EXTRUDE) {
                        self.start_extrude(None);
                    }
                    if self.button(ui, strings::DELETE) {
                        self.delete();
                    }
                }
            });
        });
    }

    pub(crate) fn status(&mut self, ui: &mut Ui, narrow: bool) {
        let (unit, size) = self.state.doc.unit();
        let row = |ui: &mut Ui| {
            let Some((grab, delta)) = self.grab.as_ref().zip(self.distance()) else {
                let hint = if self.state.editing { strings::EDIT_HINT } else { strings::OBJECT_HINT };
                ui.add(if narrow { Label::new(hint) } else { Label::new(hint).truncate() });
                return;
            };
            let typed = grab.typed.text();
            let title = format!("{}{}", grab.label, strings::lock(grab.lock));
            let [x, y, z] = delta.to_array().map(|x| show_length(x, size));
            ui.label(RichText::new(title).strong());
            if !typed.is_empty() {
                ui.label(RichText::new(format!("[{typed}] {unit}")).strong());
            }
            ui.label(format!("X {x}  Y {y}  Z {z} {unit}"));
            ui.separator();
            for (k, axis) in strings::AXES.into_iter().enumerate() {
                if self.button(ui, axis)
                    && let Some(grab) = &mut self.grab
                {
                    grab.toggle(k);
                    self.update_grab();
                }
            }
            if self.button(ui, strings::CONFIRM) {
                self.finish_grab(true);
            }
            if self.button(ui, strings::CANCEL) {
                self.finish_grab(false);
            }
            ui.add(Label::new(strings::GRAB_HINT).truncate());
        };
        if narrow {
            ui.horizontal_wrapped(row);
        } else {
            ui.horizontal(row);
        }
    }

    fn vector_rows(ui: &mut Ui, v: DVec3, unit: (&str, f64)) {
        for (axis, x) in strings::AXES.into_iter().zip(v.to_array()) {
            ui.label(axis);
            ui.label(format!("{} {}", show_length(x, unit.1), unit.0));
            ui.end_row();
        }
    }

    pub(crate) fn info(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.heading(strings::OBJECTS);
        let rows: Vec<String> = self
            .state
            .doc
            .objects()
            .iter()
            .map(
                |o| if o.visible { o.label().into() } else { format!("{} ({})", o.label(), strings::HIDDEN) },
            )
            .collect();
        ui.add_enabled_ui(self.grab.is_none(), |ui| {
            for (i, text) in rows.into_iter().enumerate() {
                let response = ui.selectable_label(self.state.active == Some(i), text);
                self.note(format!("object:{i}"), &response);
                if response.clicked() {
                    self.select_object(i);
                }
            }
        });
        let unit = self.state.doc.unit();
        if let Some(m) = &self.display.measures {
            ui.separator();
            ui.heading(strings::MESH);
            Grid::new("mesh").num_columns(2).show(ui, |ui| {
                let (name, size) = unit;
                let mut row = |what: &str, value: String| {
                    ui.label(what);
                    ui.label(value);
                    ui.end_row();
                };
                row("Vertices", m.vertices.to_string());
                row("Edges", m.edges.to_string());
                row("Faces", m.faces.to_string());
                row(
                    "Closed",
                    if m.closed { "yes".into() } else { format!("no, {} open edges", m.boundary_edges) },
                );
                row("Area", format!("{} {name}²", show_number(m.area / size.powi(2))));
                if m.closed {
                    row("Volume", format!("{} {name}³", show_number(m.volume / size.powi(3))));
                }
                if let Some(b) = m.bounds {
                    let [x, y, z] = b.size().to_array().map(|x| show_length(x, size));
                    row("Size", format!("{x} × {y} × {z}"));
                }
            });
        }
        ui.separator();
        ui.heading(strings::SELECTION);
        let s = &self.state;
        if s.editing {
            let e = &s.selection;
            ui.label(format!("{} vertices, {} edges, {} faces", e.verts.len(), e.edges.len(), e.faces.len()));
            if let Some(object) = s.active
                && let Some(mesh) = s.doc.mesh_of(object)
                && !e.verts.is_empty()
            {
                ui.label(if e.verts.len() == 1 {
                    "Position in the object"
                } else {
                    "Average position in the object"
                });
                let sum: DVec3 = e.verts.iter().map(|&v| mesh.positions[v as usize]).sum();
                Grid::new("position").num_columns(2).show(ui, |ui| {
                    Self::vector_rows(ui, sum / e.verts.len() as f64, unit);
                });
                if !s.doc.objects()[object].modifiers.is_empty() {
                    ui.weak(strings::EDITING_BASE);
                }
            }
        } else if let Some(object) = s.active.map(|i| &s.doc.objects()[i]) {
            ui.label(object.label());
            Grid::new("position").num_columns(2).show(ui, |ui| Self::vector_rows(ui, object.translate, unit));
            for m in object.modifiers.iter() {
                ui.label(format!("Modifier: {}{}", m.kind, if m.enabled { "" } else { " (off)" }));
            }
        } else {
            ui.weak(strings::NONE);
        }
        if !self.display.issues.is_empty() {
            ui.separator();
            ui.heading(strings::SKIPPED);
            for issue in &self.display.issues {
                ui.colored_label(theme::error(ui.visuals()), issue);
            }
        }
    }

    pub(crate) fn dialogs(&mut self, ui: &Ui) {
        let Some(dialog) = self.dialog.take() else {
            return;
        };
        let response = Modal::new(Id::unique("dialog")).show(ui.ctx(), |ui| {
            ui.set_max_width(460.0);
            match &dialog {
                Dialog::Notice { title, lines } => {
                    ui.heading(title);
                    for line in lines {
                        ui.colored_label(theme::error(ui.visuals()), line);
                    }
                }
                Dialog::Discard(_) => {
                    ui.heading(strings::DISCARD_TITLE);
                }
                Dialog::Help => {
                    Grid::new("help").num_columns(2).show(ui, |ui| {
                        for (what, how) in strings::HELP_ROWS {
                            ui.strong(what);
                            ui.label(how);
                            ui.end_row();
                        }
                    });
                    ui.separator();
                    ui.label(strings::ABOUT);
                    ui.hyperlink_to(strings::LICENCES, LICENCES_PAGE);
                }
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let discard = matches!(dialog, Dialog::Discard(_)) && self.button(ui, strings::DISCARD);
                let keep = if matches!(dialog, Dialog::Discard(_)) { strings::KEEP } else { strings::CLOSE };
                (discard, self.button(ui, keep))
            })
            .inner
        });
        let (discard, close) = response.inner;
        match dialog {
            Dialog::Discard(doc) if discard => self.open(*doc),
            _ if close || response.should_close() => {}
            dialog => self.dialog = Some(dialog),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_short() {
        for (x, text) in [(8000.0, "8000"), (0.0, "0"), (936.433_545, "936.434"), (1e-5, "1.0000e-5")] {
            assert_eq!(show_number(x), text);
        }
        assert_eq!((show_length(-1e-14, 1.0), show_length(25.4, 25.4)), ("0".into(), "1".into()));
    }
}
