> **Superseded.** This is the track's original proposal, kept for the record.
> The settled format is [../MESH-FORMAT.md](https://github.com/verdantbloom/pocketcad/blob/main/MESH-FORMAT.md).

# pocketmesh: proposed shared mesh document format, v1 (draft for reconciliation)

Proposed by the mesh-rust track for the four mesh tracks (node, rust, swift, kotlin). Status: proposal. It
is written to sit beside the CAD format in `../SPEC.md` and reuses its conventions and its conformance
style. Sources for the facts used here are in `RESEARCH.md`.

## 1. Summary

- Two formats, two jobs.
  - **`.pmesh`** (this document): the editable native document. One JSON file. Keeps quads and n-gons,
    edge data, the modifier stack, objects and materials. A file saved by one mesh app must open in the others.
  - **glTF 2.0 binary (`.glb`)**: interchange with the rest of the world. Export is lossy: glTF has only
    points, lines and triangles, uses metres and +Y up. Import gives triangles.
- A CAD document (`pocketcad` v1) is imported by embedding it unchanged in an object and evaluating it to a
  triangle mesh (section 7).
- Conformance is tested by invariants (counts, closedness, bounding box, area, volume), never by comparing
  one app's output with another's.

## 2. Conventions

Same as the CAD spec, so a CAD result drops in without conversion:

- Millimetres, degrees, right-handed, Z up.
- Faces wind counter-clockwise seen from outside.
- JSON text, UTF-8, no byte-order mark. Unknown object members must be preserved on save where practical and
  must never cause rejection (forward compatibility). Unknown `type` values are handled as section 6 says.
- Numbers:
  - Coordinates and other real values are IEEE binary32 values. A writer emits any decimal that parses back
    to the same binary32; a reader parses the decimal and rounds to binary32. `NaN` and infinities are invalid.
  - Indices and counts are integers in `0 .. 2^31-1`, written without a fraction or exponent.
- Ids are non-empty strings, unique within their array (`materials`, `meshes`, `objects`, and modifiers
  within one object).

## 3. Document

```json
{
  "format": "pocketmesh",
  "version": 1,
  "name": "...",
  "materials": [ ... ],
  "meshes": [ ... ],
  "objects": [ ... ]
}
```

Readers reject a file whose `format` differs or whose `version` is greater than they support.

### 3.1 Material

All fields required. Names and meanings follow glTF `pbrMetallicRoughness` so export is a copy.

| field | type | meaning |
|---|---|---|
| id, name | string | |
| baseColor | [r,g,b,a] | linear, each 0..1 |
| metallic | number | 0..1 |
| roughness | number | 0..1 |
| emissive | [r,g,b] | linear, each >= 0 |
| doubleSided | bool | |

Textures are out of v1 (open question 3).

### 3.2 Mesh

Face-vertex layout (the same idea as USD `faceVertexCounts` / `faceVertexIndices`).

| field | type | meaning |
|---|---|---|
| id | string | |
| positions | [x,y,z, ...] | 3 numbers per vertex, object space |
| faceCounts | [n, ...] | corners per face, each >= 3 |
| faceVerts | [i, ...] | vertex index per corner, faces concatenated; length = sum of faceCounts |
| faceMaterial | [k, ...] or absent | per face, index into `materialSlots`; absent means all 0 |
| faceSmooth | [0 or 1, ...] or absent | per face; absent means all 0 (flat) |
| materialSlots | [material id, ...] | may be empty; a face whose slot does not exist uses the default material |
| edges | object or absent | sparse edge data, below |
| uv | [u,v, ...] or absent | 2 numbers per corner, in `faceVerts` order; v up, (0,0) bottom left |
| color | [r,g,b,a, ...] or absent | 4 numbers per corner, linear |

Edges. Every pair of consecutive corners of a face is implicitly an edge. The `edges` object lists only
edges that carry data or that have no face (wire edges):

```json
"edges": { "verts": [a,b, a,b, ...], "crease": [..], "sharp": [..], "seam": [..] }
```

`verts` holds pairs with `a < b`. `crease` (0..1), `sharp` (0/1) and `seam` (0/1) are each either absent or
have one entry per listed pair. An edge that is not listed has crease 0, sharp 0, seam 0.

A mesh is valid when:

1. `positions` length is a multiple of 3 and all numbers are finite;
2. every index is in range;
3. no face repeats a vertex;
4. array lengths agree as described;
5. no edge pair is listed twice.

The following are allowed and must be preserved: non-manifold edges (more than two faces), wire edges, loose
vertices, open boundaries, two faces over the same vertices. Faces with holes do not exist in v1.

Vertex, face and corner order is significant and is preserved on load and save.

Derived, not stored: face normals, shading normals (averaged over the smooth faces around a vertex, split at
`sharp` edges and at flat faces), tangents, the triangulation used for display.

### 3.3 Object

| field | type | meaning |
|---|---|---|
| id, name | string | |
| parent | id of an EARLIER object, or null | parents first, so one pass and no cycles |
| translate | [x,y,z] | mm |
| rotate | [x,y,z] | degrees; rotate about X, then Y, then Z (as the CAD `transform` feature) |
| scale | [x,y,z] | no component may be 0 |
| visible | bool | |
| data | object | `{ "type": "mesh", "mesh": "<mesh id>" }`, or `{ "type": "cad", "document": { ...pocketcad v1... } }`, or `{ "type": "empty" }` |
| modifiers | [ ... ] | applied in array order; may be empty |

Local matrix = T * Rz * Ry * Rx * S. World matrix = parent world * local. Several objects may share one mesh.

## 4. Evaluation

The evaluated mesh of an object = its base mesh (or evaluated CAD document) passed through each enabled
modifier in order. Evaluation is a pure function of the document. Modifiers work in object space. The
evaluated mesh is never stored in the file.

## 5. Modifiers

Common fields: `id`, `type`, `enabled` (bool). All fields listed are required.

### Core set (exact semantics; every app must implement)

| type | fields | semantics |
|---|---|---|
| mirror | axes [x,y,z] bools, merge bool, mergeDistance | For each enabled axis in the order X, Y, Z: append a copy reflected through the object-space plane `axis = 0`, with corner order reversed in every copied face. If `merge`, a vertex whose distance to that plane is <= `mergeDistance` is not duplicated: it is moved onto the plane and shared by both halves. A face whose vertices all lie on the plane is not duplicated. |
| array | count >= 1, offset [x,y,z] | Output is `count` copies; copy k is translated by k * offset. No merging. |
| triangulate | (none) | Each face with n > 3 corners becomes n-2 triangles covering the same area with the same orientation, using only the face's own vertices. The choice of diagonals is free. |
| subdivision | scheme "catmull-clark" or "simple", levels 0..6 | Section 5.1. |
| weld | distance >= 0 | Vertices closer than `distance` are merged (clusters are formed in vertex-index order: a vertex joins the lowest-index earlier vertex within range). Faces left with fewer than 3 distinct vertices are removed. |
| solidify | thickness (signed) | Each vertex gets a copy displaced by -thickness along its vertex normal (unit average of adjacent face normals); the copy's faces are reversed; each boundary edge is bridged with a quad. A closed input yields two closed shells. |

### Extended set (checked by invariants only; an app may leave them unimplemented)

| type | fields | invariants |
|---|---|---|
| boolean | operation "union" / "subtract" / "intersect", object (id of an earlier object) | Operand is the other object's evaluated mesh, taken into this object's space. Inputs must be closed. Result is closed; volume and bounding box match the set-theoretic result within tolerance. |
| bevel | width > 0, segments >= 1 | Result is closed if the input was; bounding box does not grow. |
| decimate | ratio 0..1 | Face count <= ceil(ratio * triangulated input face count); bounding box within tolerance. |

A reader that meets a modifier type it does not implement keeps it in the document, skips it during
evaluation and tells the user. It must not reject the file or drop the modifier on save.

### 5.1 Subdivision rules

One level replaces a mesh with V + E + F vertices (old vertices, one per edge, one per face), in that order,
and one quad per old corner. For a face with corners c0..c(n-1), the quad for corner i is
(vertex i, edge point of edge i -> i+1, face point, edge point of edge i-1 -> i). Edges are numbered in order
of first appearance when walking `faceVerts`. Wire edges and loose vertices are dropped.

`simple`: face point = centroid of the face's vertices; edge point = midpoint; vertices do not move.

`catmull-clark`:

- Face point = centroid of the face's vertices.
- An edge is **hard** if it has exactly one face (boundary), more than two faces, or `sharp` is 1. Otherwise
  it is smooth with weight w = its `crease`.
- Edge point: hard edge -> midpoint M. Smooth edge -> S = (both endpoints + both adjacent face points) / 4,
  and the result is S + w * (M - S).
- Vertex point, for a vertex P with n edges, k of them hard:
  - k >= 3: P stays.
  - k = 2: C = (6 P + A + B) / 8 where A and B are the far ends of the two hard edges.
  - k < 2: Sm = (Q + 2 R + (n - 3) P) / n, with Q the average of adjacent face points and R the average of
    the midpoints of its edges. The result is Sm + wv * (P - Sm), where wv is the average `crease` of its edges.
- A new edge that lies along an old edge inherits `sharp` and `crease`; other new edges get 0.
- UVs and colours are interpolated linearly (as in `simple`) in v1.
- New faces inherit `faceMaterial` and `faceSmooth`.

The fractional crease rule above is this proposal's own, chosen because it is short and deterministic. It
is not claimed to equal Blender's or OpenSubdiv's result for 0 < crease < 1 (open question 2).

## 6. Rejection

Reject with a readable error: wrong `format`, unsupported `version`, duplicate id, reference to a missing or
later id, invalid mesh (section 3.2), non-finite number, zero scale, `count < 1`, `levels` out of range.
Do not reject: unknown members, unknown modifier types, unknown `data.type` (keep, show as an empty object).

## 7. Importing a CAD document

1. **Linked import.** Create an object with `data = { "type": "cad", "document": <the pocketcad v1 JSON,
   unchanged> }`. Its base mesh is the result of evaluating the CAD document exactly as `../SPEC.md`
   defines (single in-order pass, result = feature `root`), which is a closed triangle mesh already in
   millimetres, Z up, counter-clockwise. No unit or axis conversion. Modifiers may be stacked on top. The
   base mesh cannot be edited in edit mode; the CAD document stays intact for a CAD app to reopen.
2. **Convert to mesh.** Replaces `data` with a new `mesh` holding the evaluated triangles: vertices welded
   when their positions are bit-identical, all faces flat, one default material slot. An app may offer to
   merge coplanar adjacent triangles into n-gons afterwards; that is an editing operation, not part of the
   format.
3. An app without a CAD evaluator (or without booleans) must still load the file, keep the object, draw a
   placeholder and say why. Conformance fixtures for CAD import are a separate, optional profile.

The reverse direction (mesh to CAD) is not defined.

## 8. glTF 2.0 export and import

Export, per visible object with geometry:

- Evaluate, then triangulate. Positions p (mm, Z up) become (p.x, p.z, -p.y) * 0.001 (metres, +Y up); this
  is a rotation, so winding is unchanged. Directions use the same axis mapping without the scale.
- One glTF mesh per object; one primitive (mode 4, TRIANGLES) per material slot in use.
- Vertices are split where position, shading normal or uv differ. `NORMAL` is always written; `TEXCOORD_0`
  with v flipped (glTF's origin is top left) when `uv` exists; `COLOR_0` when `color` exists.
- Materials map field for field onto `pbrMetallicRoughness` / `emissiveFactor` / `doubleSided`, with
  `alphaMode` "OPAQUE" when baseColor alpha is 1, else "BLEND".
- Object transforms are baked into node matrices after the same axis and unit change; hierarchy is kept.
- Optional: the complete `.pmesh` document may be stored in the glTF root `extras.pocketmesh`. A pocketmesh
  app that finds it may offer to open the editable document instead of the triangles.
- No vendor extension is required. `FB_ngon_encoding` is not used: it is an unmerged pull request.

Import: every TRIANGLES primitive becomes triangle faces (strips and fans are expanded; points and lines are
ignored); inverse axis and unit change; vertices welded when position bits match; materials mapped back;
normals discarded except to set `faceSmooth`; textures ignored in v1.

## 9. Conformance

Shared fixtures live in a top-level `mesh-fixtures/` folder (to be created at reconciliation). Each fixture
is a `.pmesh` plus an `expected.json`. Expected values are derived by hand from the rules above, never
copied from an app.

1. **Round trip.** Load then save gives a document equal in structure: same ids, order, integers; reals
   equal as binary32.
2. **Evaluation.** For each object: exact vertex, edge and face counts for the core modifiers; closed or not
   (every directed edge matched by exactly one opposite edge); bounding box, surface area and volume within
   1e-3 relative (absolute 1e-6 when the expected value is 0).
3. **Rejection.** Each invalid fixture is refused with an error.
4. **Export.** The exported `.glb` passes the Khronos glTF-Validator with no errors, and its triangle count,
   bounding box (in metres, Y up) and area match.

Starter fixtures: unit cube; cube + mirror X with merge; cube + array 3; cube + triangulate (12 faces);
cube + subdivision simple level 1 (26 vertices, 48 edges, 24 faces, volume unchanged); cube + catmull-clark
level 1 (same counts; each face point at the face centre, each edge point and vertex point per 5.1); open
plane + solidify; an n-gon prism; a non-manifold "three faces on one edge" mesh that must survive a round
trip; a linked CAD box.

## 10. Why this shape (and what was rejected)

| Choice | Reason | Rejected |
|---|---|---|
| One JSON file with inline arrays | Four independent implementations; every platform has a JSON parser; matches the CAD format; diffable | Base64 or GLB-style binary chunks (smaller, but opaque and more code in each app); ZIP container (needs a zip library on every platform). Revisit if files pass tens of MB. |
| Face counts + corner indices | Keeps n-gons; trivial to read and write; same as USD | Storing a half-edge or BMesh structure (implementation detail); triangles + n-gon hints in glTF |
| glTF as export only | glTF has no polygon mode, no edge data, no modifier concept | Making glTF + `extras` the native format (every app would need a full glTF reader and writer just to save) |
| Sparse edge list keyed by vertex pair | No dependence on an implementation's edge numbering | A full edge array (redundant with faces, can disagree) |
| Normals derived from smooth/sharp flags | Small, always consistent | Stored custom normals (later version) |
| Euler degrees X, Y, Z | Same as the CAD `transform` | Quaternions (better for animation, which is out of scope) |
| Core vs extended modifiers | Lets phone apps ship without booleans or bevel yet still open every file | Requiring all modifiers everywhere |

## 11. Open questions for reconciliation

1. Is inline JSON acceptable for the phone tracks' memory limits, or is a binary side-car wanted from v1?
2. Fractional creases: keep the simple blend in 5.1, restrict v1 to crease 0 or 1, or specify OpenSubdiv's
   rule after someone reads it?
3. Textures: add `baseColorTexture` with images embedded as base64 PNG, or wait for a container?
4. Should a `.pmesh` be allowed to embed several CAD documents, or reference them by file name?
5. Float width: binary32 as proposed, or binary64 to match the CAD tolerance work?
6. Do the tracks want a shared `mesh-fixtures/` folder owned by one track, or generated from a script?
7. File extension and media type: `.pmesh` is a placeholder.
