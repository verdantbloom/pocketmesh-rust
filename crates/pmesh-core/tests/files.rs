//! Documents, GLB and STL.

use std::sync::Arc;

use pmesh_core::conformance::same_json;
use pmesh_core::io::{glb, stl};
use pmesh_core::measure::measure;
use pmesh_core::primitives::cuboid;
use pmesh_core::{DVec3, Document, EdgeAttrs};
use serde_json::{Value, json};

/// Two objects with everything the format has, and unknown fields in every place.
fn rich() -> Value {
    let cube = serde_json::from_str::<Value>(&Document::default().to_text()).expect("JSON");
    let mut mesh = cube["meshes"][0].clone();
    for (key, value) in [
        ("id", json!("m")),
        ("faceMaterial", json!([0, 0, 0, 1, 1, 9])),
        ("faceSmooth", json!([1, 1, 0, 0, 0, 0])),
        ("looseEdges", json!([0, 6])),
        ("edgeAttrs", json!({ "tension": [7], "edges": [0, 1, 0, 3], "crease": [0.5, 1], "seam": [0, 1] })),
        ("cornerAttrs", json!({ "uv0": vec![0.25; 48], "uv1": "later" })),
        ("weights", json!([1.5, 2])),
    ] {
        mesh[key] = value;
    }
    json!({
        "future": { "keep": [1, 2.50, null] },
        "format": "pocketmesh", "version": 1, "name": "rich", "displayUnit": "in",
        "materials": [
            { "id": "red", "baseColor": [1, 0, 0, 1], "metallic": 0, "ior": 1.45 },
            { "id": "glass", "name": "Glass", "alphaMode": "BLEND", "baseColor": [0.9, 0.9, 1, 0.3] },
        ],
        "meshes": [mesh, { "positions": [], "faceSizes": [], "corners": [], "id": "empty" }],
        "objects": [
            {
                "id": "a", "name": "A", "parent": null, "mesh": "m", "translate": [1, 2, 3],
                "rotate": [90, 0, 45], "scale": [1, 2, 1], "visible": true, "materialSlots": ["glass", "red"],
                "modifiers": [{
                    "id": "x", "type": "array", "enabled": true, "note": "kept",
                    "params": { "count": 2, "offset": [50, 0, 0], "spin": 3 },
                }],
                "source": { "kind": "pocketcad", "document": { "format": "pocketcad" } },
            },
            { "id": "b", "parent": "a", "mesh": "m", "translate": [0, 0, 60], "rotate": [0, 0, 0], "scale": [-1, 1, 1] },
            { "id": "c", "translate": [0, 0, 0], "rotate": [0, 0, 0], "scale": [1, 1, 1], "visible": false },
        ],
        "extras": { "other-app": { "zoom": 3 } },
    })
}

#[test]
fn everything_in_a_file_survives_editing_and_saving() {
    let mut json = rich();
    let mut doc = Document::parse(&json.to_string()).expect("valid");
    let saved = doc.to_text();
    assert!(same_json(&serde_json::from_str(&saved).expect("JSON"), &json));
    // The order of the fields stays too.
    assert!(saved.starts_with(r#"{"future":{"keep":[1,2.5,null]},"format":"pocketmesh""#), "{saved}");

    doc.set_translate(1, DVec3::new(0.5, 0.0, 0.0)).expect("fits");
    let mut data = doc.meshes()[0].data.clone();
    Arc::make_mut(&mut data.positions)[0].x = 0.1;
    data.face_smooth = None;
    data.edge_attrs = Some(Arc::new(EdgeAttrs { edges: vec![[1, 2]], ..EdgeAttrs::default() }));
    doc.set_mesh(0, data);
    json["objects"][1]["translate"] = json!([0.5, 0, 0]);
    json["meshes"][0]["positions"][0] = json!(0.1);
    json["meshes"][0].as_object_mut().expect("a mesh").shift_remove("faceSmooth");
    json["meshes"][0]["edgeAttrs"] = json!({ "tension": [7], "edges": [1, 2] });
    assert!(same_json(&serde_json::from_str(&doc.to_text()).expect("JSON"), &json));
}

#[test]
fn bad_documents_are_refused_in_words() {
    fn at(path: &str) -> impl Fn(&mut Value, Value) {
        move |json, value| *json.pointer_mut(path).unwrap_or_else(|| panic!("no {path}")) = value
    }
    for (path, value, message) in [
        (
            "/format",
            json!("obj"),
            "This is not a pocketmesh document: \"format\" is \"obj\", expected \"pocketmesh\".",
        ),
        (
            "/version",
            json!(2),
            "This document has version 2, which is newer than this app: it reads version 1.",
        ),
        ("/version", json!("1"), "Unsupported \"version\" \"1\": this app reads version 1."),
        ("/displayUnit", json!("ft"), "\"displayUnit\" must be mm, cm, m or in, not \"ft\"."),
        ("/objects", json!(3), "\"objects\" must be a list, not 3."),
        ("/meshes/1/id", json!("m"), "Mesh \"m\": this id is used more than once."),
        ("/meshes/0/id", json!(5), "Mesh number 1: \"id\" must be text, not 5."),
        (
            "/objects/1/parent",
            json!("c"),
            "Object \"b\": parent \"c\" comes later in the list; it must come earlier.",
        ),
        ("/objects/1/parent", json!("z"), "Object \"b\": parent \"z\" does not exist."),
        ("/objects/1/mesh", json!("z"), "Object \"b\": mesh \"z\" does not exist."),
        ("/objects/0/materialSlots/0", json!("z"), "Object \"a\": material \"z\" does not exist."),
        ("/objects/0/scale/1", json!(0), "Object \"a\": \"scale\" must not contain 0."),
        (
            "/objects/0/translate",
            json!([1, 2]),
            "Object \"a\": \"translate\" has 2 numbers, but 3 are needed.",
        ),
        (
            "/objects/0/modifiers/0/type",
            json!(1),
            "Object \"a\": modifier \"x\": \"type\" must be text, not 1.",
        ),
        (
            "/objects/0/modifiers/0/type",
            json!("boolean"),
            "Object \"a\": modifier \"x\": \"operand\" is missing.",
        ),
        (
            "/meshes/0/positions/4",
            json!(null),
            "Mesh \"m\": \"positions\" entry 4 must be a number, not null.",
        ),
        (
            "/meshes/0/corners/0",
            json!(1.5),
            "Mesh \"m\": \"corners\" entry 0 is 1.5, which is not one of the 8 vertices, counted from 0.",
        ),
        (
            "/meshes/0/corners/0",
            json!(-1),
            "Mesh \"m\": \"corners\" entry 0 is -1, which is not one of the 8 vertices, counted from 0.",
        ),
        (
            "/meshes/0/faceSizes/0",
            json!(5),
            "Mesh \"m\": \"corners\" has 24 entries, but \"faceSizes\" adds up to 25.",
        ),
        ("/meshes/0/faceSmooth/0", json!(2), "Mesh \"m\": \"faceSmooth\" entry 0 is 2, which is not 0 or 1."),
        (
            "/meshes/0/looseEdges",
            json!([3, 3]),
            "Mesh \"m\": \"looseEdges\" pair 0 joins vertex 3 to itself.",
        ),
        (
            "/meshes/0/looseEdges",
            json!([3]),
            "Mesh \"m\": \"looseEdges\" must hold pairs, but has 1 numbers.",
        ),
        (
            "/meshes/0/edgeAttrs/crease",
            json!([1]),
            "Mesh \"m\": \"crease\" has 1 numbers, but 2 are needed, one for each edge listed.",
        ),
        (
            "/meshes/0/cornerAttrs/uv0",
            json!([1]),
            "Mesh \"m\": \"uv0\" has 1 numbers, but 48 are needed, 2 for each corner.",
        ),
        (
            "/materials/0/baseColor",
            json!([1]),
            "Material \"red\": \"baseColor\" has 1 numbers, but 4 are needed.",
        ),
    ] {
        let mut json = rich();
        at(path)(&mut json, value);
        let problems = Document::parse(&json.to_string()).expect_err(path);
        assert!(problems.contains(&message.to_owned()), "{path}: {problems:?}");
    }
    let parse = |text: &str| Document::parse(text).expect_err("refused").join("");
    assert!(parse("{").starts_with("The file is not valid JSON: "));
    assert!(parse("[]").contains("must hold a JSON object"));
    // Not finite as a double.
    let huge = Document::default().to_text().replacen("-10", "1e999", 1);
    assert!(parse(&huge).contains("not valid JSON"));
}

#[test]
fn unfinished_work_is_accepted() {
    // Two faces that run the same way along an edge, a third on it, and a vertex on its own.
    let mut json: Value = serde_json::from_str(&Document::default().to_text()).expect("JSON");
    json["meshes"][0]["positions"] = json!([0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 1, 1, 1, 9, 9, 9]);
    json["meshes"][0]["faceSizes"] = json!([3, 3, 3]);
    json["meshes"][0]["corners"] = json!([0, 1, 2, 0, 1, 3, 1, 0, 4]);
    let doc = Document::parse(&json.to_string()).expect("accepted");
    assert!(!measure(&doc.scene().mesh).closed);
}

#[test]
fn transforms_go_through_parents_and_mirrors_stay_right_side_out() {
    let mut json = rich();
    json["objects"][0]["modifiers"] = json!([]);
    json["meshes"][0]["looseEdges"] = json!([]);
    let doc = Document::parse(&json.to_string()).expect("valid");
    let m = doc.world_matrices();
    // About X by 90 degrees and then Z by 45: Y goes to Z, with the scale of 2 applied first.
    let y = m[0].transform_vector3(DVec3::Y);
    assert!(y.distance(DVec3::Z * 2.0) < 1e-12, "{y}");
    let origin = m[1].transform_point3(DVec3::ZERO);
    let half = 60.0 * 0.5_f64.sqrt();
    assert!(origin.distance(DVec3::new(1.0 + half, 2.0 - half, 3.0)) < 1e-12, "{origin}");
    let got = measure(&doc.scene().mesh);
    assert!(got.closed);
    assert!((got.volume - 2.0 * 16000.0).abs() < 1e-6, "{}", got.volume);
}

/// Splits a GLB into its JSON and its binary chunk, checking the frame around them.
fn open_glb(bytes: &[u8]) -> (Value, &[u8]) {
    let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 bytes")) as usize;
    assert_eq!((&bytes[..4], word(4), word(8)), (&b"glTF"[..], 2, bytes.len()));
    let length = word(12);
    assert_eq!((&bytes[16..20], length % 4), (&b"JSON"[..], 0));
    let (json, rest) = (&bytes[20..20 + length], 20 + length);
    assert_eq!((word(rest), &bytes[rest + 4..rest + 8]), (bytes.len() - rest - 8, &b"BIN\0"[..]));
    let json: Value = serde_json::from_slice(json).expect("JSON");
    let binary = &bytes[rest + 8..];
    assert_eq!(json["buffers"][0]["byteLength"], binary.len());
    (json, binary)
}

/// Values of an accessor as numbers, checking that they lie inside the buffer.
fn values(json: &Value, binary: &[u8], index: &Value) -> Vec<f64> {
    let a = &json["accessors"][index.as_u64().expect("an index") as usize];
    let view = &json["bufferViews"][a["bufferView"].as_u64().expect("a view") as usize];
    let number = |v: &Value| v.as_u64().expect("a number") as usize;
    let (at, length) = (number(&view["byteOffset"]), number(&view["byteLength"]));
    assert_eq!(at % 4, 0);
    let bytes = &binary[at..at + length];
    let list: Vec<f64> = match number(&a["componentType"]) {
        5126 => bytes.as_chunks().0.iter().map(|&b| f32::from_le_bytes(b).into()).collect(),
        5125 => bytes.as_chunks().0.iter().map(|&b| u32::from_le_bytes(b).into()).collect(),
        _ => bytes.as_chunks().0.iter().map(|&b| u16::from_le_bytes(b).into()).collect(),
    };
    let size = match a["type"].as_str() {
        Some("SCALAR") => 1,
        Some("VEC2") => 2,
        Some("VEC3") => 3,
        _ => 4,
    };
    assert_eq!(list.len(), size * number(&a["count"]));
    list
}

#[test]
fn a_block_as_glb() {
    let mut doc = Document::default();
    doc.set_mesh(0, cuboid(DVec3::new(20.0, 30.0, 40.0)));
    let out = glb::write(&doc).expect("a file");
    assert!(out.issues.is_empty());
    let (json, binary) = open_glb(&out.bytes);
    let primitive = &json["meshes"][0]["primitives"][0];
    let position = &primitive["attributes"]["POSITION"];
    let (points, normals) =
        (values(&json, binary, position), values(&json, binary, &primitive["attributes"]["NORMAL"]));
    let indices = values(&json, binary, &primitive["indices"]);
    assert_eq!((points.len() / 3, normals.len() / 3, indices.len() / 3), (24, 24, 12));

    // Metres with Y up: 20 x 30 x 40 mm becomes 0.02 x 0.04 x 0.03.
    let accessor = &json["accessors"][position.as_u64().expect("an index") as usize];
    for (k, half) in [0.01, 0.02, 0.015].into_iter().enumerate() {
        assert!((accessor["max"][k].as_f64().expect("a number") - half).abs() < 1e-8);
        assert!((accessor["min"][k].as_f64().expect("a number") + half).abs() < 1e-8);
    }
    // Every triangle faces the way its normals point.
    let point = |list: &[f64], i: f64| DVec3::from_slice(&list[3 * i as usize..]);
    for t in indices.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|i| point(&points, i));
        let n = (b - a).cross(c - a).normalize();
        assert!(t.iter().all(|&i| point(&normals, i).distance(n) < 1e-6));
        assert!(a.dot(n) > 0.0);
    }
}

#[test]
fn glb_has_materials_children_and_modifiers() {
    let out = glb::write(&Document::parse(&rich().to_string()).expect("valid")).expect("a file");
    let (json, binary) = open_glb(&out.bytes);
    assert_eq!(json["nodes"][0]["children"], json!([1]));
    assert_eq!(json["scenes"][0]["nodes"], json!([0, 2]));
    assert!(json["nodes"][2].get("mesh").is_none());
    // Slots 0 and 1 have a material; slot 9 does not exist, and b has no slots at all.
    let names: Vec<&Value> =
        json["materials"].as_array().expect("a list").iter().map(|m| &m["name"]).collect();
    assert_eq!(names, [&json!("Glass"), &Value::Null, &json!("Default")]);
    let primitives = json["meshes"][0]["primitives"].as_array().expect("a list");
    let triangles = |p: &Value| values(&json, binary, &p["indices"]).len() / 3;
    assert_eq!(primitives.iter().map(triangles).collect::<Vec<_>>(), [12, 8, 4], "two copies");
    let uv = values(&json, binary, &primitives[0]["attributes"]["TEXCOORD_0"]);
    assert_eq!(uv[..2], [0.25, 0.75], "v is flipped");
}

#[test]
fn a_block_as_stl() {
    let bytes = stl::write(&cuboid(DVec3::new(20.0, 30.0, 40.0))).expect("a file");
    assert_eq!(bytes.len(), 684);
    assert_eq!(bytes[80..84], 12u32.to_le_bytes());
    let empty = pmesh_core::MeshData::default();
    assert!(stl::write(&empty).is_err());
    let mut doc = Document::default();
    doc.set_mesh(0, empty);
    assert!(glb::write(&doc).is_err());
}
