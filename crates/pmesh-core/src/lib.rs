//! Mesh modelling without a browser, a window or a graphics card. The app sits on top of this crate.
//!
//! Lengths are millimetres, angles degrees, Z is up, faces run counter-clockwise seen from outside.

pub mod camera;
pub mod conformance;
pub mod data;
pub mod doc;
pub mod edit;
pub mod io;
pub mod measure;
pub mod modifiers;
pub mod normals;
pub mod ops;
pub mod pick;
pub mod primitives;
pub mod select;
pub mod triangulate;
pub mod undo;

pub use data::{EdgeAttrs, MeshData, Topology, pair};
pub use doc::Document;
pub use glam::{DMat4, DVec2, DVec3};
pub use select::{Element, SelectMode, Selection};
