//! The fixed script behind `?selftest=1`: the core, end to end, in whatever it was compiled for.

use pmesh_core::io::{glb, stl};
use pmesh_core::measure::measure;
use pmesh_core::undo::History;
use pmesh_core::{DVec3, Document, Selection, ops};

fn check(ok: bool, what: &str) -> Result<(), String> {
    if ok { Ok(()) } else { Err(format!("failed: {what}")) }
}

pub fn run() -> Result<(), String> {
    let mut doc = Document::default();
    let start = doc.clone();
    let mesh = doc.meshes()[0].data.clone();
    let m = measure(&mesh);
    check((m.vertices, m.edges, m.faces, m.closed) == (8, 12, 6, true), "the counts of the cube")?;
    check(m.volume == 8000.0, "the volume of the cube")?;

    let top = (0..8).filter(|&v| mesh.positions[v as usize].z > 0.0).collect();
    let selection = Selection::of_verts(&mesh, top);
    check((selection.verts.len(), selection.faces.len()) == (4, 1), "selecting the top")?;
    doc.set_mesh(0, ops::translate(&mesh, &selection.verts, DVec3::Z * 10.0)?);
    let mut history = History::default();
    history.record("Grab", start.clone(), &doc);
    let moved = doc.clone();
    check((measure(&doc.scene().mesh).volume - 12000.0).abs() < 1e-6, "the volume after moving the top")?;
    history.undo(&mut doc);
    check(doc == start, "undo")?;
    history.redo(&mut doc);
    check(doc == moved, "redo")?;

    let again = Document::parse(&doc.to_text()).map_err(|e| e.join(" "))?;
    check(again == doc, "saving and loading")?;
    let glb = glb::write(&again)?.bytes;
    check(glb.starts_with(b"glTF") && glb[8..12] == (glb.len() as u32).to_le_bytes(), "the GLB")?;
    check(stl::write(&again.scene().mesh)?.len() == 684, "the STL")
}

#[cfg(test)]
#[test]
fn the_script_passes() {
    assert_eq!(run(), Ok(()));
}
