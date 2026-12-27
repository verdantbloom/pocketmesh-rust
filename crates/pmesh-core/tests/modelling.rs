//! Editing, undo and the acceptance criteria of milestone M0.

use std::collections::BTreeSet;
use std::sync::Arc;

use pmesh_core::camera::{Camera, StandardView, View};
use pmesh_core::edit::EditMesh;
use pmesh_core::measure::{Measures, measure};
use pmesh_core::modifiers::{Modifier, Scheme, evaluate, mirror, subdivide, triangulate_mesh};
use pmesh_core::pick::{Target, pick_edge, pick_face, pick_vertex};
use pmesh_core::primitives::cuboid;
use pmesh_core::triangulate::triangulate;
use pmesh_core::undo::History;
use pmesh_core::{DVec2, DVec3, Document, EdgeAttrs, Element, MeshData, SelectMode, Selection, ops};
use proptest::prelude::*;
use serde_json::json;

fn set<const N: usize>(items: [u32; N]) -> BTreeSet<u32> {
    items.into()
}

fn block() -> MeshData {
    cuboid(DVec3::new(20.0, 30.0, 40.0))
}

/// A pentagon, a wire edge and three faces on one edge, with every optional list.
fn odd_mesh() -> MeshData {
    let p = [(0, 0, 0), (4, 0, 0), (5, 3, 0), (2, 5, 0), (-1, 3, 0), (2, -2, 3), (2, -2, -3), (9, 9, 9)];
    let corners = vec![0, 1, 2, 3, 4, 1, 0, 5, 0, 1, 6];
    let n = corners.len();
    MeshData {
        positions: Arc::new(p.map(|(x, y, z)| DVec3::new(x.into(), y.into(), z.into())).to_vec()),
        face_sizes: Arc::new(vec![5, 3, 3]),
        corners: Arc::new(corners),
        face_material: Some(Arc::new(vec![0, 2, 1])),
        face_smooth: Some(Arc::new(vec![true, false, true])),
        loose_edges: Some(Arc::new(vec![[7, 5]])),
        edge_attrs: Some(Arc::new(EdgeAttrs {
            edges: vec![[0, 1], [2, 3], [5, 7]],
            crease: Some(vec![0.5, 1.0, 0.25]),
            sharp: Some(vec![true, false, true]),
            seam: None,
        })),
        uv0: Some(Arc::new((0..n).map(|i| [i as f64, 0.5]).collect())),
        color0: Some(Arc::new((0..n).map(|i| [i as f64 / 16.0, 0.0, 1.0, 1.0]).collect())),
    }
}

fn counts(m: &Measures) -> [usize; 3] {
    [m.vertices, m.edges, m.faces]
}

fn check_links(mesh: &MeshData) -> EditMesh {
    let m = EditMesh::from_data(mesh).expect("a valid mesh");
    m.validate().expect("sound links");
    m
}

#[test]
fn a_block_has_exact_measures() {
    let m = measure(&block());
    assert_eq!(counts(&m), [8, 12, 6]);
    assert!(m.closed);
    assert_eq!((m.volume, m.area), (24000.0, 5200.0));
    let b = m.bounds.expect("bounds");
    assert_eq!((b.min, b.max), (DVec3::new(-10.0, -15.0, -20.0), DVec3::new(10.0, 15.0, 20.0)));
}

#[test]
fn the_editing_structure_gives_back_the_same_lists() {
    for mesh in [block(), odd_mesh(), MeshData::default()] {
        assert_eq!(check_links(&mesh).to_data(), mesh);
    }
}

#[test]
fn links_survive_moving_and_deleting() {
    let mut m = check_links(&block());
    let v = m.verts().next().expect("a vertex");
    m.set_position(v, DVec3::splat(99.0));
    m.validate().expect("sound after moving");
    m.vert_kill(v);
    m.validate().expect("sound after removing a vertex");
    assert_eq!(counts(&measure(&m.to_data())), [7, 9, 3]);

    let open = ops::delete_faces(&block(), &set([1])).expect("a face");
    check_links(&open);
    let got = measure(&open);
    assert_eq!((counts(&got), got.boundary_edges, got.closed), ([8, 12, 5], 4, false));
    // What only the deleted face used goes with it; what was loose before stays.
    let left = ops::delete_faces(&odd_mesh(), &set([0])).expect("a face");
    assert_eq!(counts(&measure(&left)), [5, 6, 2]);
    assert!(ops::delete_faces(&block(), &set([])).is_err());
}

#[test]
fn bad_faces_and_edges_are_refused() {
    let mut m = EditMesh::default();
    let v: Vec<_> = (0..3).map(|i| m.vert_create(DVec3::splat(i.into()))).collect();
    assert!(m.face_create(&v[..2]).is_err());
    assert!(m.face_create(&[v[0], v[1], v[0]]).is_err());
    assert!(m.edge_create(v[0], v[0]).is_err());
    assert_eq!(m.edge_create(v[0], v[1]), m.edge_create(v[1], v[0]));
    m.validate().expect("sound");
}

#[test]
fn moving_the_top_and_undoing_it() {
    let mut doc = Document::default();
    doc.set_mesh(0, block());
    let before = doc.clone();
    let mut history = History::default();

    let top = Selection::of_faces(&block(), set([1]));
    let moved = ops::translate(&block(), &top.verts, DVec3::Z * 10.0).expect("fits");
    let volume = measure(&moved).volume;
    assert!((volume - 20.0 * 30.0 * 50.0).abs() < 1e-6 * volume);
    doc.set_mesh(0, moved);
    history.record("Grab", before.clone(), &doc);
    let after = doc.clone();

    assert_eq!(history.undo(&mut doc), Some("Grab"));
    assert_eq!(doc, before);
    assert_eq!(history.undo(&mut doc), None);
    assert_eq!(history.redo(&mut doc), Some("Grab"));
    assert_eq!(doc, after);
    assert!(ops::translate(&block(), &top.verts, DVec3::Z * f64::INFINITY).is_err());
}

fn extruded(mesh: &MeshData, faces: BTreeSet<u32>, by: f64) -> (MeshData, BTreeSet<u32>) {
    let e = ops::extrude(mesh, &faces).expect("faces to extrude");
    let selection = Selection::of_faces(&e.mesh, e.faces);
    let mesh = ops::translate(&e.mesh, &selection.verts, e.normal * by).expect("fits");
    check_links(&mesh);
    (mesh, selection.faces)
}

#[test]
fn extruding_one_face_adds_a_block() {
    let (mesh, faces) = extruded(&block(), set([1]), 5.0);
    let m = measure(&mesh);
    assert_eq!((counts(&m), m.closed), ([12, 20, 10], true));
    assert!((m.volume - 20.0 * 30.0 * 45.0).abs() < 1e-9);
    assert_eq!(faces.len(), 1);
    // Again from the result.
    let m = measure(&extruded(&mesh, faces, 5.0).0);
    assert_eq!((counts(&m), m.closed), ([16, 28, 14], true));
    assert!((m.volume - 20.0 * 30.0 * 50.0).abs() < 1e-9);
}

#[test]
fn faces_that_touch_are_extruded_as_one() {
    let e = ops::extrude(&block(), &set([1, 3])).expect("faces");
    let m = measure(&e.mesh);
    // Six vertices around two faces, whose outline has six edges: six new vertices, six new faces.
    assert_eq!((counts(&m), m.closed, e.faces.len()), ([14, 24, 12], true, 2));
    // Faces that do not touch get a region each.
    let e = ops::extrude(&block(), &set([0, 1])).expect("faces");
    let m = measure(&e.mesh);
    assert_eq!((counts(&m), m.closed), ([16, 28, 14], true));
    assert_eq!(e.normal, DVec3::Z);
    assert!(ops::extrude(&block(), &set([])).is_err());
}

#[test]
fn a_lone_quad_becomes_a_solid() {
    let mut quad = block();
    for f in [5, 4, 3, 2, 0] {
        quad = ops::delete_faces(&quad, &set([f])).expect("a face");
    }
    assert_eq!(counts(&measure(&quad)), [4, 4, 1]);
    let m = measure(&extruded(&quad, set([0]), 7.0).0);
    assert_eq!((counts(&m), m.closed), ([8, 12, 6], true));
    assert!((m.volume - 20.0 * 30.0 * 7.0).abs() < 1e-9);
}

#[test]
fn extruding_keeps_attributes() {
    let e = ops::extrude(&odd_mesh(), &set([0])).expect("a face");
    check_links(&e.mesh);
    let top = *e.faces.first().expect("the new face") as usize;
    assert!(e.mesh.face_smooth.as_ref().expect("smooth")[top]);
    let attrs = e.mesh.edge_attrs.as_ref().expect("edge attributes");
    // [0, 1] and [2, 3] now exist twice, [5, 7] once.
    assert_eq!(attrs.edges.len(), 5);
    let uv = e.mesh.uv0.as_ref().expect("uv");
    assert_eq!(uv.len(), e.mesh.corners.len());
}

#[test]
fn clicks_select_in_every_mode() {
    let mesh = block();
    let mut s = Selection::default();
    s.click(&mesh, Some(Element::Vertex(4)), false);
    s.click(&mesh, Some(Element::Vertex(5)), true);
    assert_eq!((s.verts.len(), s.edges.len(), s.faces.len()), (2, 1, 0));
    s.click(&mesh, Some(Element::Vertex(6)), true);
    s.click(&mesh, Some(Element::Vertex(7)), true);
    assert_eq!((s.edges.len(), &s.faces), (4, &set([1])));
    s.click(&mesh, Some(Element::Vertex(7)), true);
    assert_eq!((s.verts.len(), s.faces.len()), (3, 0));
    s.click(&mesh, Some(Element::Edge([0, 1])), false);
    assert_eq!((s.verts.len(), s.edges.len()), (2, 1));
    s.click(&mesh, Some(Element::Face(0)), false);
    assert_eq!((s.verts.len(), s.edges.len(), s.faces.len()), (4, 4, 1));
    assert_eq!(s.faces_to_delete(&mesh, SelectMode::Face), set([0]));
    assert_eq!(s.faces_to_delete(&mesh, SelectMode::Vertex).len(), 5);
    s.click(&mesh, None, false);
    assert_eq!(s, Selection::default());
    assert_eq!(Selection::all(&mesh, SelectMode::Edge).edges.len(), 12);
}

#[test]
fn picking_takes_what_is_in_front() {
    let mesh = block();
    let targets: Vec<Target> = triangulate(&mesh)
        .iter()
        .map(|t| Target {
            points: t.corners.map(|c| mesh.positions[mesh.corners[c as usize] as usize]),
            object: 0,
            face: t.face,
        })
        .collect();
    for perspective in [false, true] {
        let mut camera = Camera { height: 100.0, perspective, ..Camera::default() };
        camera.set_view(StandardView::Top);
        let view = View { camera: &camera, size: DVec2::splat(500.0) };
        let (hit, _) = pick_face(&view.ray(DVec2::splat(250.0)), &targets).expect("the top");
        assert_eq!(hit.face, 1);
        assert!(pick_face(&view.ray(DVec2::ZERO), &targets).is_none());

        let corner = view.project(mesh.positions[6]).expect("in view");
        // In parallel projection vertex 2 is exactly below vertex 6 and hidden by it.
        let near = corner + DVec2::new(3.0, 3.0);
        assert_eq!(pick_vertex(&view, near, &mesh.positions, &targets), Some(6));
        assert_eq!(pick_vertex(&view, DVec2::splat(250.0), &mesh.positions, &targets), None);
        let edges = [[2, 3], [6, 7]].map(|e: [usize; 2]| e.map(|v| mesh.positions[v]));
        let middle = view.project(DVec3::new(0.0, 15.0, 20.0)).expect("in view");
        assert_eq!(pick_edge(&view, middle, &edges, &targets), Some(1));
        assert_eq!(pick_vertex(&view, corner, &mesh.positions[..4], &targets), None, "hidden");
    }
}

#[test]
fn catmull_clark_puts_the_points_of_a_cube_where_the_rules_say() {
    let cube = subdivide(&cuboid(DVec3::splat(2.0)), Scheme::CatmullClark);
    let p = &cube.positions;
    // Corner: F = 1/3, R = 2/3, P = 1, n = 3, so (F + 2R) / 3 = 5/9.
    assert!(p[6].distance(DVec3::splat(5.0 / 9.0)) < 1e-15);
    // Edge point: (ends 1 + 1, faces 1 + 0) / 4 = 3/4 on two axes.
    assert!(p[8..20].iter().all(|e| (e.length() - 0.75 * 2f64.sqrt()).abs() < 1e-15));
    assert!(p[20..].iter().all(|f| f.length() == 1.0));

    // On an open mesh a corner follows its two boundary edges: A/8 + 3P/4 + B/8.
    let mut quad = block();
    for f in [5, 4, 3, 2, 0] {
        quad = ops::delete_faces(&quad, &set([f])).expect("a face");
    }
    let (a, b, c) = (quad.positions[3], quad.positions[0], quad.positions[1]);
    assert_eq!(subdivide(&quad, Scheme::CatmullClark).positions[0], a / 8.0 + b * 0.75 + c / 8.0);
}

#[test]
fn modifiers_keep_attributes_and_explain_themselves() {
    let mesh = odd_mesh();
    let modifier = |kind: &str, params: serde_json::Value| Modifier {
        id: kind.into(),
        kind: kind.into(),
        enabled: true,
        params: params.as_object().cloned().unwrap_or_default(),
    };
    let run = |kind: &str, params| evaluate(&mesh, &[modifier(kind, params)]);
    for (kind, params) in [
        ("mirror", json!({ "axes": [true, true, false], "merge": true, "mergeDistance": 0.001 })),
        ("array", json!({ "count": 3, "offset": [1, 2, 3] })),
        ("triangulate", json!({})),
        ("subdivide", json!({ "levels": 2, "scheme": "catmull-clark" })),
        ("subdivide", json!({ "levels": 1, "scheme": "simple" })),
    ] {
        let out = run(kind, params);
        assert_eq!(out.issues, [""; 0], "{kind}");
        let (m, corners) = (&out.mesh, out.mesh.corners.len());
        assert_ne!(m, &mesh);
        assert_eq!(m.face_sizes.iter().sum::<u32>() as usize, corners);
        assert_eq!(m.uv0.as_ref().map(|v| v.len()), Some(corners), "{kind}");
        assert_eq!(m.color0.as_ref().map(|v| v.len()), Some(corners));
        assert_eq!(m.face_material.as_ref().map(|v| v.len()), Some(m.face_sizes.len()));
        // Every edge that is listed exists, so nothing is lost on the way through the editing structure.
        assert_eq!(&check_links(m).to_data(), m, "{kind}");
    }
    for (kind, params, why) in [
        ("mirror", json!({ "axes": [true] }), "\"axes\" must be three"),
        ("array", json!({ "count": 0, "offset": [0, 0, 0] }), "\"count\" must be a whole number from 1"),
        ("array", json!({ "count": 4_000_000_000u32, "offset": [0, 0, 0] }), "too large"),
        ("subdivide", json!({ "levels": 7, "scheme": "simple" }), "0 to 6"),
        ("solidify", json!({}), "does not have it yet"),
        ("melt", json!({}), "does not know this type"),
    ] {
        let out = run(kind, params);
        assert_eq!(out.mesh, mesh);
        assert!(out.issues[0].contains(why), "{:?}", out.issues);
    }
    let off = Modifier { enabled: false, ..modifier("melt", json!({})) };
    assert!(evaluate(&mesh, &[off]).issues.is_empty());
}

// ------------------------------------------------------------------------------------------- properties

/// A block after a few extrusions and deletions, chosen by the numbers.
fn grown(steps: &[(u8, u32, i8)]) -> MeshData {
    let mut mesh = block();
    for &(kind, face, by) in steps {
        let count = mesh.face_sizes.len() as u32;
        if count == 0 {
            break;
        }
        let faces = set([face % count, (face / 7) % count]);
        mesh = if kind % 4 == 0 {
            ops::delete_faces(&mesh, &faces).expect("faces exist")
        } else {
            extruded(&mesh, faces, f64::from(by) / 4.0).0
        };
    }
    mesh
}

fn steps() -> impl Strategy<Value = Vec<(u8, u32, i8)>> {
    prop::collection::vec(any::<(u8, u32, i8)>(), 0..8)
}

proptest! {
    #[test]
    fn edits_keep_the_links_sound(steps in steps()) {
        let mesh = grown(&steps);
        prop_assert_eq!(&check_links(&mesh).to_data(), &mesh);
    }

    #[test]
    fn save_then_load_is_the_identity(steps in steps(), x in any::<[f64; 3]>()) {
        let mut mesh = grown(&steps);
        if let Some(p) = Arc::make_mut(&mut mesh.positions).first_mut() {
            *p = DVec3::from(x.map(|x| if x.is_finite() { x } else { 0.1 }));
        }
        let mut doc = Document::default();
        doc.set_mesh(0, mesh);
        let again = Document::parse(&doc.to_text()).expect("valid");
        prop_assert_eq!(again.meshes()[0].data.positions.clone(), doc.meshes()[0].data.positions.clone());
        prop_assert_eq!(again.to_text(), doc.to_text());
    }

    /// Extrusion alone never opens a closed mesh, and neither do the modifiers.
    #[test]
    fn closed_stays_closed(faces in prop::collection::vec(any::<u32>(), 0..5)) {
        let steps: Vec<_> = faces.into_iter().map(|f| (1, f, 9)).collect();
        let mesh = grown(&steps);
        prop_assert!(measure(&mesh).closed);
        prop_assert!(measure(&subdivide(&mesh, Scheme::CatmullClark)).closed);
        prop_assert!(measure(&mirror(&mesh, 0, None)).closed);
        let cut = triangulate_mesh(&mesh);
        prop_assert!(measure(&cut).closed);
        prop_assert!((measure(&cut).volume - measure(&mesh).volume).abs() < 1e-6);
    }
}
