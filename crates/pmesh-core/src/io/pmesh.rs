//! The shared document format, version 1. Reading checks everything the format asks to reject and says what
//! is wrong in words; writing puts the known values back among the fields that were read.

use std::collections::HashMap;
use std::sync::Arc;

use glam::DVec3;
use serde_json::Value;

use crate::doc::{Document, Fields, Material, Mesh, Object};
use crate::modifiers::Modifier;
use crate::{EdgeAttrs, MeshData};

/// Reading stops after this many problems; more would not help anyone.
const MAX_PROBLEMS: usize = 50;
const UNITS: [&str; 4] = ["mm", "cm", "m", "in"];

type Read<T> = Result<T, String>;

// ---------------------------------------------------------------------------------------------- reading

pub fn read(text: &str) -> Result<Document, Vec<String>> {
    let json: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| vec![format!("The file is not valid JSON: {e}.")])?;
    let Value::Object(mut fields) = json else {
        return Err(vec!["This is not a pocketmesh document: the file must hold a JSON object.".into()]);
    };
    read_head(&fields).map_err(|e| vec![e])?;

    let mut problems = Vec::new();
    let mut list = |key: &str| match items(&mut fields, key) {
        Ok(list) => list,
        Err(e) => {
            problems.push(format!("{e}."));
            vec![]
        }
    };
    let (materials, meshes, objects) = (list("materials"), list("meshes"), list("objects"));
    let material_ids = ids("Material", &materials, &mut problems);
    let mesh_ids = ids("Mesh", &meshes, &mut problems);
    let object_ids = ids("Object", &objects, &mut problems);

    // The materials are never changed, so their fields go back where they came from.
    fields.insert("materials".into(), materials.iter().cloned().map(Value::Object).collect());
    let materials = each("Material", materials, &mut problems, |_, m| read_material(&m));
    let meshes = each("Mesh", meshes, &mut problems, |_, m| read_mesh(m));
    let objects = each("Object", objects, &mut problems, |i, o| {
        read_object(o, i, &material_ids, &mesh_ids, &object_ids)
    });
    problems.truncate(MAX_PROBLEMS);
    if problems.is_empty() { Ok(Document::new(fields, materials, meshes, objects)) } else { Err(problems) }
}

fn read_head(fields: &Fields) -> Read<()> {
    if fields.get("format").and_then(Value::as_str) != Some("pocketmesh") {
        let format = show(fields.get("format"));
        return Err(format!(
            "This is not a pocketmesh document: \"format\" is {format}, expected \"pocketmesh\"."
        ));
    }
    let version = fields.get("version");
    match version.and_then(Value::as_f64) {
        Some(1.0) => {}
        Some(v) if v > 1.0 => {
            return Err(format!(
                "This document has version {v}, which is newer than this app: it reads version 1."
            ));
        }
        _ => return Err(format!("Unsupported \"version\" {}: this app reads version 1.", show(version))),
    }
    text(fields, "name").map_err(|e| format!("{e}."))?;
    match fields.get("displayUnit") {
        None => Ok(()),
        Some(Value::String(unit)) if UNITS.contains(&unit.as_str()) => Ok(()),
        other => Err(format!("\"displayUnit\" must be mm, cm, m or in, not {}.", show(other))),
    }
}

/// Short text for a value in a message.
fn show(value: Option<&Value>) -> String {
    let Some(value) = value else { return "missing".into() };
    match value {
        Value::Array(_) => "a list".into(),
        Value::Object(_) => "an object".into(),
        _ => {
            let text = value.to_string();
            if text.chars().count() > 40 {
                text.chars().take(37).chain("...".chars()).collect()
            } else {
                text
            }
        }
    }
}

/// Takes a list of objects out of `fields`, leaving null in its place.
fn items(fields: &mut Fields, key: &str) -> Read<Vec<Fields>> {
    let list = match fields.get_mut(key).map(Value::take) {
        Some(Value::Array(list)) => list,
        other => return Err(format!("\"{key}\" must be a list, not {}", show(other.as_ref()))),
    };
    let object = |(i, item)| match item {
        Value::Object(fields) => Ok(fields),
        other => Err(format!("\"{key}\" entry {i} must be an object, not {}", show(Some(&other)))),
    };
    list.into_iter().enumerate().map(object).collect()
}

fn label(kind: &str, index: usize, fields: &Fields) -> String {
    match fields.get("id") {
        Some(Value::String(id)) => format!("{kind} \"{id}\""),
        _ => format!("{kind} number {}", index + 1),
    }
}

/// Position of each id. Reports ids that are missing or used twice.
fn ids(kind: &str, list: &[Fields], problems: &mut Vec<String>) -> HashMap<String, usize> {
    let mut out = HashMap::new();
    for (i, fields) in list.iter().enumerate() {
        let label = label(kind, i, fields);
        match fields.get("id") {
            Some(Value::String(id)) if !id.is_empty() => {
                if out.contains_key(id) {
                    problems.push(format!("{label}: this id is used more than once."));
                } else {
                    out.insert(id.clone(), i);
                }
            }
            other => problems.push(format!("{label}: \"id\" must be text, not {}.", show(other))),
        }
    }
    out
}

fn each<T>(
    kind: &str,
    list: Vec<Fields>,
    problems: &mut Vec<String>,
    mut read: impl FnMut(usize, Fields) -> Read<T>,
) -> Vec<T> {
    let mut out = Vec::with_capacity(list.len());
    for (i, fields) in list.into_iter().enumerate() {
        let label = label(kind, i, &fields);
        match read(i, fields) {
            Ok(item) => out.push(item),
            Err(e) => problems.push(format!("{label}: {e}.")),
        }
    }
    out
}

fn text(fields: &Fields, key: &str) -> Read<String> {
    match fields.get(key) {
        None => Ok(String::new()),
        Some(Value::String(text)) => Ok(text.clone()),
        other => Err(format!("\"{key}\" must be text, not {}", show(other))),
    }
}

fn number(fields: &Fields, key: &str, default: f64) -> Read<f64> {
    match fields.get(key) {
        None => Ok(default),
        Some(value) => {
            value.as_f64().ok_or_else(|| format!("\"{key}\" must be a number, not {}", show(Some(value))))
        }
    }
}

fn flag(fields: &Fields, key: &str, default: bool) -> Read<bool> {
    match fields.get(key) {
        None => Ok(default),
        Some(value) => value
            .as_bool()
            .ok_or_else(|| format!("\"{key}\" must be true or false, not {}", show(Some(value)))),
    }
}

fn numbers(value: &Value, key: &str) -> Read<Vec<f64>> {
    let Value::Array(list) = value else {
        return Err(format!("\"{key}\" must be a list of numbers, not {}", show(Some(value))));
    };
    let number = |(i, v): (usize, &Value)| {
        // Numbers too large for a double are refused by the JSON reader.
        v.as_f64().ok_or_else(|| format!("\"{key}\" entry {i} must be a number, not {}", show(Some(v))))
    };
    list.iter().enumerate().map(number).collect()
}

fn fixed<const N: usize>(fields: &Fields, key: &str) -> Read<Option<[f64; N]>> {
    let Some(value) = fields.get(key) else { return Ok(None) };
    let list = numbers(value, key)?;
    let count = list.len();
    list.try_into().map(Some).map_err(|_| format!("\"{key}\" has {count} numbers, but {N} are needed"))
}

/// Takes a list of numbers out of `fields`, leaving null in its place. None when there is no such field.
fn take(fields: &mut Fields, key: &str) -> Read<Option<Vec<f64>>> {
    fields.get_mut(key).map(|value| numbers(&value.take(), key)).transpose()
}

fn need(fields: &mut Fields, key: &str) -> Read<Vec<f64>> {
    take(fields, key)?.ok_or_else(|| format!("\"{key}\" is missing"))
}

/// Takes a list that must have `count` groups of `N` numbers.
fn take_groups<const N: usize>(
    fields: &mut Fields,
    key: &str,
    count: usize,
    of: &str,
) -> Read<Option<Vec<[f64; N]>>> {
    let Some(list) = take(fields, key)? else { return Ok(None) };
    if list.len() != count * N {
        let each = if N == 1 { "one".to_owned() } else { N.to_string() };
        let (got, needed) = (list.len(), count * N);
        return Err(format!("\"{key}\" has {got} numbers, but {needed} are needed, {each} for each {of}"));
    }
    Ok(Some(list.as_chunks::<N>().0.to_vec()))
}

/// Takes a list with one flag, 0 or 1, for each of `count` things.
fn take_flags(fields: &mut Fields, key: &str, count: usize, of: &str) -> Read<Option<Vec<bool>>> {
    let Some(list) = take_groups::<1>(fields, key, count, of)? else { return Ok(None) };
    let flag = |(i, [x]): (usize, [f64; 1])| match x {
        0.0 => Ok(false),
        1.0 => Ok(true),
        _ => Err(format!("\"{key}\" entry {i} is {x}, which is not 0 or 1")),
    };
    list.into_iter().enumerate().map(flag).collect::<Read<_>>().map(Some)
}

fn whole(list: &[f64], key: &str, limit: usize, what: &str) -> Read<Vec<u32>> {
    let index = |(i, &x): (usize, &f64)| {
        if x >= 0.0 && x.fract() == 0.0 && x < limit as f64 {
            Ok(x as u32)
        } else {
            Err(format!("\"{key}\" entry {i} is {x}, which is not {what}"))
        }
    };
    list.iter().enumerate().map(index).collect()
}

fn vertex_indices(list: &[f64], key: &str, vertices: usize) -> Read<Vec<u32>> {
    whole(list, key, vertices, &format!("one of the {vertices} vertices, counted from 0"))
}

fn take_pairs(fields: &mut Fields, key: &str, vertices: usize) -> Read<Option<Vec<[u32; 2]>>> {
    let Some(list) = take(fields, key)? else { return Ok(None) };
    let list = vertex_indices(&list, key, vertices)?;
    let (pairs, rest) = list.as_chunks::<2>();
    if !rest.is_empty() {
        return Err(format!("\"{key}\" must hold pairs, but has {} numbers", list.len()));
    }
    match pairs.iter().position(|[a, b]| a == b) {
        Some(i) => Err(format!("\"{key}\" pair {i} joins vertex {} to itself", pairs[i][0])),
        None => Ok(Some(pairs.to_vec())),
    }
}

fn read_mesh(mut fields: Fields) -> Read<Mesh> {
    let f = &mut fields;
    let list = need(f, "positions")?;
    let (positions, rest) = list.as_chunks::<3>();
    if !rest.is_empty() {
        return Err(format!(
            "\"positions\" must hold x, y, z for each vertex, but has {} numbers",
            list.len()
        ));
    }
    let positions: Vec<DVec3> = positions.iter().map(|&p| p.into()).collect();
    let vertices = positions.len();

    let sizes = need(f, "faceSizes")?;
    if let Some(i) = sizes.iter().position(|&n| n.is_nan() || n < 3.0) {
        return Err(format!("face {i} has {} corners; a face needs at least 3", sizes[i]));
    }
    let face_sizes = whole(&sizes, "faceSizes", u32::MAX as usize, "a whole number of corners")?;
    let faces = face_sizes.len();
    let corners = need(f, "corners")?;
    let total: u64 = face_sizes.iter().map(|&n| u64::from(n)).sum();
    if total != corners.len() as u64 {
        let got = corners.len();
        return Err(format!("\"corners\" has {got} entries, but \"faceSizes\" adds up to {total}"));
    }
    let corners = vertex_indices(&corners, "corners", vertices)?;

    let mut data = MeshData {
        positions: Arc::new(positions),
        face_sizes: Arc::new(face_sizes),
        corners: Arc::new(corners),
        ..MeshData::default()
    };
    let mut last_face = vec![usize::MAX; vertices];
    for (i, face) in data.faces().enumerate() {
        for &v in face {
            if std::mem::replace(&mut last_face[v as usize], i) == i {
                return Err(format!("face {i} uses vertex {v} more than once"));
            }
        }
    }

    if let Some(list) = take_groups::<1>(f, "faceMaterial", faces, "face")? {
        let slots = whole(list.as_flattened(), "faceMaterial", u32::MAX as usize, "a whole number from 0")?;
        data.face_material = Some(Arc::new(slots));
    }
    data.face_smooth = take_flags(f, "faceSmooth", faces, "face")?.map(Arc::new);
    data.loose_edges = take_pairs(f, "looseEdges", vertices)?.map(Arc::new);
    match f.get_mut("edgeAttrs") {
        None => {}
        Some(Value::Object(attrs)) => {
            let edges = take_pairs(attrs, "edges", vertices)?.ok_or("\"edgeAttrs\" needs \"edges\"")?;
            let count = edges.len();
            let crease = take_groups::<1>(attrs, "crease", count, "edge listed")?;
            data.edge_attrs = Some(Arc::new(EdgeAttrs {
                edges,
                crease: crease.map(|v| v.into_flattened()),
                sharp: take_flags(attrs, "sharp", count, "edge listed")?,
                seam: take_flags(attrs, "seam", count, "edge listed")?,
            }));
        }
        other => return Err(format!("\"edgeAttrs\" must be an object, not {}", show(other.as_deref()))),
    }
    match f.get_mut("cornerAttrs") {
        None => {}
        Some(Value::Object(attrs)) => {
            data.uv0 = take_groups(attrs, "uv0", data.corners.len(), "corner")?.map(Arc::new);
            data.color0 = take_groups(attrs, "color0", data.corners.len(), "corner")?.map(Arc::new);
        }
        other => return Err(format!("\"cornerAttrs\" must be an object, not {}", show(other.as_deref()))),
    }
    Ok(Mesh { id: text(&fields, "id")?, data, fields: Arc::new(fields) })
}

fn read_material(fields: &Fields) -> Read<Material> {
    let alpha_mode = text(fields, "alphaMode")?;
    if !["", "OPAQUE", "MASK", "BLEND"].contains(&alpha_mode.as_str()) {
        return Err(format!("\"alphaMode\" must be OPAQUE, MASK or BLEND, not \"{alpha_mode}\""));
    }
    Ok(Material {
        name: text(fields, "name")?,
        base_color: fixed(fields, "baseColor")?.unwrap_or([1.0; 4]),
        metallic: number(fields, "metallic", 1.0)?,
        roughness: number(fields, "roughness", 1.0)?,
        emissive: fixed(fields, "emissive")?.unwrap_or([0.0; 3]),
        alpha_mode,
        alpha_cutoff: number(fields, "alphaCutoff", 0.5)?,
        double_sided: flag(fields, "doubleSided", false)?,
    })
}

type Ids = HashMap<String, usize>;

/// Finds something by its id. Null and a missing field are none.
fn find(value: Option<&Value>, what: &str, ids: &Ids) -> Read<Option<usize>> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(id)) if ids.contains_key(id) => Ok(Some(ids[id])),
        other => Err(format!("{what} {} does not exist", show(other))),
    }
}

/// Finds an object that comes before the one at `index`.
fn find_earlier(value: Option<&Value>, what: &str, ids: &Ids, index: usize) -> Read<Option<usize>> {
    let found = find(value, what, ids)?;
    match found {
        Some(at) if at == index => Err(format!("{what} {} is the object itself", show(value))),
        Some(at) if at > index => {
            Err(format!("{what} {} comes later in the list; it must come earlier", show(value)))
        }
        _ => Ok(found),
    }
}

fn read_object(
    mut fields: Fields,
    index: usize,
    materials: &Ids,
    meshes: &Ids,
    objects: &Ids,
) -> Read<Object> {
    let vector = |key: &str| -> Read<DVec3> {
        Ok(fixed::<3>(&fields, key)?.ok_or_else(|| format!("\"{key}\" is missing"))?.into())
    };
    let (translate, rotate, scale) = (vector("translate")?, vector("rotate")?, vector("scale")?);
    if scale.to_array().contains(&0.0) {
        return Err("\"scale\" must not contain 0".into());
    }
    let slots = match fields.get("materialSlots") {
        None => vec![],
        Some(Value::Array(list)) => list
            .iter()
            .map(|id| {
                find(Some(id), "material", materials)?.ok_or_else(|| "material null does not exist".into())
            })
            .collect::<Read<_>>()?,
        other => return Err(format!("\"materialSlots\" must be a list of ids, not {}", show(other))),
    };
    let parent = find_earlier(fields.get("parent"), "parent", objects, index)?;
    let mesh = find(fields.get("mesh"), "mesh", meshes)?;
    let visible = flag(&fields, "visible", true)?;
    let modifiers = match fields.get_mut("modifiers") {
        None => vec![],
        Some(value) => read_modifiers(value, objects, index)?,
    };
    Ok(Object {
        id: text(&fields, "id")?,
        name: text(&fields, "name")?,
        parent,
        mesh,
        translate,
        rotate,
        scale,
        visible,
        slots,
        modifiers: Arc::new(modifiers),
        fields: Arc::new(fields),
    })
}

/// Modifiers are never changed, so their fields stay in `value`.
fn read_modifiers(value: &Value, objects: &Ids, object: usize) -> Read<Vec<Modifier>> {
    let mut holder = Fields::new();
    holder.insert("modifiers".into(), value.clone());
    let list = items(&mut holder, "modifiers")?;
    let mut problems = Vec::new();
    ids("modifier", &list, &mut problems);
    let out = each("modifier", list, &mut problems, |_, mut m| {
        let kind = match m.get("type") {
            Some(Value::String(kind)) => kind.clone(),
            other => return Err(format!("\"type\" must be text, not {}", show(other))),
        };
        let params = match m.get_mut("params").map(Value::take) {
            None => Fields::new(),
            Some(Value::Object(params)) => params,
            other => return Err(format!("\"params\" must be an object, not {}", show(other.as_ref()))),
        };
        if kind == "boolean" && find_earlier(params.get("operand"), "operand", objects, object)?.is_none() {
            return Err("\"operand\" is missing".into());
        }
        Ok(Modifier { id: text(&m, "id")?, kind, enabled: flag(&m, "enabled", true)?, params })
    });
    match problems.first() {
        Some(problem) => Err(problem.trim_end_matches('.').to_owned()),
        None => Ok(out),
    }
}

// ---------------------------------------------------------------------------------------------- writing

/// Whole numbers are written without a decimal point.
fn json(x: f64) -> Value {
    let whole = x.fract() == 0.0 && x.abs() < 9e15 && !(x == 0.0 && x.is_sign_negative());
    if whole { Value::from(x as i64) } else { Value::from(x) }
}

fn reals(list: impl IntoIterator<Item = f64>) -> Value {
    list.into_iter().map(json).collect()
}

fn integers(list: impl IntoIterator<Item = u32>) -> Value {
    list.into_iter().map(Value::from).collect()
}

fn flags(list: &[bool]) -> Value {
    integers(list.iter().map(|&on| u32::from(on)))
}

/// Puts a value where the field was, or at the end when it is new. None removes the field.
fn put(fields: &mut Fields, key: &str, value: Option<Value>) {
    match value {
        Some(value) => {
            fields.insert(key.into(), value);
        }
        None => {
            fields.shift_remove(key);
        }
    }
}

/// The object at `key`, new when there was none.
fn inside<'a>(fields: &'a mut Fields, key: &str) -> &'a mut Fields {
    if !matches!(fields.get(key), Some(Value::Object(_))) {
        fields.insert(key.into(), Value::Object(Fields::new()));
    }
    fields.get_mut(key).and_then(Value::as_object_mut).expect("just put there")
}

fn write_mesh(mesh: &Mesh) -> Value {
    let mut fields = Fields::clone(&mesh.fields);
    let f = &mut fields;
    let data = &mesh.data;
    let pairs = |list: &[[u32; 2]]| integers(list.as_flattened().iter().copied());
    put(f, "positions", Some(reals(data.positions.iter().flat_map(|p| p.to_array()))));
    put(f, "faceSizes", Some(integers(data.face_sizes.iter().copied())));
    put(f, "corners", Some(integers(data.corners.iter().copied())));
    put(f, "faceMaterial", data.face_material.as_ref().map(|v| integers(v.iter().copied())));
    put(f, "faceSmooth", data.face_smooth.as_ref().map(|v| flags(v)));
    put(f, "looseEdges", data.loose_edges.as_ref().map(|v| pairs(v)));
    if let Some(attrs) = &data.edge_attrs {
        let f = inside(f, "edgeAttrs");
        put(f, "edges", Some(pairs(&attrs.edges)));
        put(f, "crease", attrs.crease.as_ref().map(|v| reals(v.iter().copied())));
        put(f, "sharp", attrs.sharp.as_ref().map(|v| flags(v)));
        put(f, "seam", attrs.seam.as_ref().map(|v| flags(v)));
    } else {
        put(f, "edgeAttrs", None);
    }
    if data.uv0.is_some() || data.color0.is_some() || f.contains_key("cornerAttrs") {
        let f = inside(f, "cornerAttrs");
        put(f, "uv0", data.uv0.as_ref().map(|v| reals(v.as_flattened().iter().copied())));
        put(f, "color0", data.color0.as_ref().map(|v| reals(v.as_flattened().iter().copied())));
    }
    Value::Object(fields)
}

fn write_object(object: &Object) -> Value {
    let mut fields = Fields::clone(&object.fields);
    // The only part of an object that this app changes.
    put(&mut fields, "translate", Some(reals(object.translate.to_array())));
    Value::Object(fields)
}

pub fn write(doc: &Document) -> String {
    let mut fields = Fields::clone(&doc.fields);
    put(&mut fields, "meshes", Some(doc.meshes.iter().map(write_mesh).collect()));
    put(&mut fields, "objects", Some(doc.objects.iter().map(write_object).collect()));
    let mut text = Value::Object(fields).to_string();
    text.push('\n');
    text
}
