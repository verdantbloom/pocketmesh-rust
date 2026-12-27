//! The modal move: it starts, follows the pointer or a typed distance, and is confirmed or cancelled.

use egui::{Pos2, Rect};
use pmesh_core::camera::{Camera, View};
use pmesh_core::{DMat4, DVec2, DVec3};

use crate::app::State;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lock {
    /// 0, 1 or 2 for X, Y or Z.
    Axis(usize),
    /// The average normal of what was extruded.
    Normal,
}

/// A distance typed on the keyboard, in the unit of the document.
#[derive(Clone, Debug, Default)]
pub struct Typed {
    digits: String,
    negative: bool,
}

impl Typed {
    pub fn push(&mut self, c: char) {
        match c {
            '0'..='9' if self.digits.len() < 20 => self.digits.push(c),
            // Some layouts have a comma on the number pad.
            '.' | ',' if !self.digits.contains('.') => self.digits.push('.'),
            '-' => self.negative = !self.negative,
            _ => {}
        }
    }

    pub fn erase(&mut self) {
        if self.digits.pop().is_none() {
            self.negative = false;
        }
    }

    /// None until there is a digit.
    pub fn value(&self) -> Option<f64> {
        let x: f64 = self.digits.parse().ok()?;
        Some(if self.negative { -x } else { x })
    }

    pub fn text(&self) -> String {
        format!("{}{}", if self.negative { "-" } else { "" }, self.digits)
    }
}

/// What moves.
#[derive(Clone, Debug)]
pub enum Subject {
    /// The selected vertices of the mesh at this position.
    Elements { mesh: usize },
    /// The object at this position.
    Object(usize),
}

pub struct Grab {
    pub label: &'static str,
    pub subject: Subject,
    /// The state to go back to, by cancelling now or by undoing later.
    pub before: State,
    /// The state that the distance is applied to. Not `before` when faces were extruded in between.
    pub base: State,
    /// From world space to the space the subject lives in.
    pub to_local: DMat4,
    /// Centre of what moves, in world space.
    pub pivot: DVec3,
    /// In world space.
    pub normal: Option<DVec3>,
    pub lock: Option<Lock>,
    pub typed: Typed,
    /// Where the pointer was at the start and is now. None until it is over the view, so that its way there
    /// from a button moves nothing.
    pointer: Option<(Pos2, Pos2)>,
    /// The button went down over the view and will confirm when it comes up.
    pressed: bool,
}

impl Grab {
    pub fn new(
        label: &'static str,
        subject: Subject,
        before: State,
        base: State,
        pointer: Option<Pos2>,
    ) -> Self {
        Self {
            label,
            subject,
            before,
            base,
            to_local: DMat4::IDENTITY,
            pivot: DVec3::ZERO,
            normal: None,
            lock: None,
            typed: Typed::default(),
            pointer: pointer.map(|p| (p, p)),
            pressed: false,
        }
    }

    pub fn moved(&mut self, to: Pos2, over_view: bool) {
        match &mut self.pointer {
            Some((_, at)) => *at = to,
            None if over_view => self.pointer = Some((to, to)),
            None => {}
        }
    }

    /// A finger comes down anywhere, so what counts is how it moves from there. A mouse is there already.
    pub fn press(&mut self, at: Pos2) {
        let moved = self.pointer.map_or(egui::Vec2::ZERO, |(start, at)| at - start);
        self.pointer = Some((at - moved, at));
        self.pressed = true;
    }

    /// Whether this release confirms.
    pub fn release(&mut self) -> bool {
        std::mem::take(&mut self.pressed)
    }

    /// Locks to an axis, or frees the move when it is locked to it already.
    pub fn toggle(&mut self, axis: usize) {
        let lock = Some(Lock::Axis(axis));
        self.lock = if self.lock == lock { None } else { lock };
    }

    fn direction(&self) -> Option<DVec3> {
        match self.lock? {
            Lock::Axis(k) => Some(DVec3::AXES[k]),
            Lock::Normal => self.normal,
        }
    }

    /// The distance to move in world space. `unit` is the size of the typed unit in millimetres. A distance
    /// typed without a lock goes along X.
    pub fn delta(&self, camera: &Camera, rect: Rect, unit: f64) -> DVec3 {
        if let Some(x) = self.typed.value() {
            return self.direction().unwrap_or(DVec3::X) * (x * unit);
        }
        let by = self.pointer.map_or(egui::Vec2::ZERO, |(start, at)| at - start);
        if by == egui::Vec2::ZERO {
            return DVec3::ZERO;
        }
        let by = DVec2::new(by.x.into(), by.y.into());
        let view = View { camera, size: DVec2::new(rect.width().into(), rect.height().into()) };
        match self.direction() {
            Some(d) => d * view.move_on_axis(self.pivot, d, by),
            None => view.move_in_view(self.pivot, by),
        }
    }
}
