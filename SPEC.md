> **Shared format:** [../MESH-FORMAT.md](https://github.com/verdantbloom/pocketcad/blob/main/MESH-FORMAT.md) overrides anything below that disagrees with it.
> This track's required changes are listed in [../RECONCILIATION.md](https://github.com/verdantbloom/pocketcad/blob/main/RECONCILIATION.md).
> **Licence:** settled as 0BSD for this project's own code. Dependencies keep their own licences.

# pocketcad / mesh-rust: spec

A Blender-style polygon mesh modeler written in Rust, compiled to WebAssembly, running in the browser.
Research and sources: `RESEARCH.md`. Proposed cross-track document format: `SHARED.md`.
Status: spec only. Nothing has been built. Items marked **(unverified)** are listed again in section 15.

## 1. Goals and non-goals

Goals

1. Box-modelling workflow in a browser tab: objects, edit mode with vertex/edge/face selection, modal
   grab/rotate/scale, extrude, inset, loop cut, bevel, a non-destructive modifier stack, PBR materials.
2. Quads and n-gons are first-class. Non-manifold geometry and wire edges are representable.
3. Documents are `.pmesh` files as defined in `SHARED.md`; export to glTF 2.0 binary, OBJ and binary STL.
4. Import a pocketcad CAD document as a mesh object.
5. Works in desktop Chrome and Firefox with no server component: static files only.
6. Free and open source: app licensed `MIT OR Apache-2.0`; every dependency compatible with that.
7. A core crate with no browser dependencies, testable with plain `cargo test`, and reusable (section 13).

Non-goals

- Animation, rigging, simulation, a node system, a render engine, compositing, video.
- Reading or writing `.blend`, FBX, USD.
- Copying Blender code. Blender is GPL v2 or later; this project studies its documented behaviour only.
  Contributors cite manuals and papers, not Blender source. Text and images from the Blender manual
  (CC-BY-SA 4.0) are not copied into this project's docs.
- Multi-user editing, cloud storage, accounts.
- Phone-quality touch UI before M5. The phone tracks (swift, kotlin) own that.
- Multithreading before M5: WASM threads need cross-origin isolation headers, which a plain static host
  does not send.

## 2. Features by priority

The ordering is the track lead's judgement; no usage data was verified.

| Tier | Features | Milestone |
|---|---|---|
| 0 | Viewport (solid + wire + vertex overlay), orbit/pan/zoom, cube primitive, edit mode vertex select, grab with axis constraint and typed distance, delete faces, undo/redo, save/load `.pmesh`, export GLB and STL | M0 |
| 1 | Edge and face select modes, box select, loop and linked select, rotate and scale, extrude, inset, loop cut, merge, dissolve, more primitives, object mode with several objects, outliner, flat/smooth shading, recalculate normals, OBJ import/export | M1 |
| 2 | Modifier stack and UI: mirror, subdivision, array, solidify, triangulate, weld. Materials. glTF import. | M2 |
| 3 | Boolean modifier, CAD import, bevel (tool and modifier), knife, bridge, fill, snapping, proportional editing, crease/sharp/seam marking | M3 |
| 4 | UV unwrap by projection, UV editor, textures | M4 |
| 5 | Sculpt brushes on fixed topology, decimate, touch and pen input, worker thread for heavy jobs, offline use and autosave | M5 |
| never (v1) | Dynamic-topology sculpting, multires, shader nodes, animation | - |

## 3. Milestones

Each milestone ends in a tagged, working build. Acceptance criteria are in section 11.

### M0: cube round trip (small, end to end, really buildable)

Scope, and nothing more:

- Cargo workspace with `pmesh-core` and `pmesh-app` (section 4).
- Core: `MeshData`, the `EditMesh` kernel with construction, validation and conversion both ways, cube
  primitive, translate vertices, delete faces, snapshot undo, `.pmesh` read/write, GLB writer, binary STL
  writer, mesh measures (closedness, area, volume, bounding box).
- App: one eframe window. Left: tool column. Centre: WebGL2 viewport. Right: info panel (counts, selection).
  Orbit, pan, zoom. Tab toggles edit mode. Click and shift-click select vertices, `A` selects all, `Alt+A`
  none. `G` grabs; `X`/`Y`/`Z` constrain; digits type a distance; Enter or click confirms; Esc cancels.
  `X` or Delete removes faces that use selected vertices. Ctrl+Z / Ctrl+Shift+Z. Open, Save, Export GLB,
  Export STL through `<input type=file>` and Blob download.
- A scripted self-test reachable at `?selftest=1` (section 11).

Build steps for M0 (to be run by whoever implements it; not run during this spec task):

1. `export CARGO_TARGET_DIR=pocketcad/mesh-rust/target` (`/home` is 95% full).
2. Pin `wasm-bindgen = "=0.2.130"` in `pmesh-app`. Trunk 0.22.3 picks the CLI version from `Cargo.lock`,
   and `~/.cache/trunk/wasm-bindgen-0.2.130` and `wasm-opt-version_131` are already on this machine, so no
   tool download is needed. egui 0.38.1 asks for wasm-bindgen 0.2.126 or newer, so the pin is in range.
   The sibling crates pin wasm-bindgen exactly, so the matching set is web-sys and js-sys 0.3.107 and
   wasm-bindgen-futures 0.4.80 (the newest releases, 0.3.108 and 0.4.81, require wasm-bindgen =0.2.131).
   The alternative is to take 0.2.131 everywhere and let Trunk download that CLI from GitHub.
3. `cargo test -p pmesh-core` (native).
4. `cargo build -p pmesh-app --target wasm32-unknown-unknown` to settle the eframe feature set
   **(unverified)**: start with `default-features = false, features = ["glow", "default_fonts"]`.
5. `trunk build --release` in `crates/pmesh-app`, then `trunk serve` and open in Chrome and Firefox.
6. The first build needs network access to crates.io: eframe and egui are not in the local cargo cache.

### M1: core modelling

Tier 1 list. Adds `earcut` for n-gon display triangulation, a BVH for picking, and the operator framework
(section 7.3).

### M2: modifiers and materials

Evaluation cache, the six core modifiers of `SHARED.md` section 5, modifier panel (add, remove, reorder,
enable, apply), material list and per-face assignment, glTF import, mirror clipping during transforms.

### M3: booleans, CAD import, harder tools

Boolean modifier through `manifold-rust`; CAD import (linked and convert); bevel; knife; bridge; fill;
snapping; proportional editing; edge marking.

### M4: UVs and textures

Projection unwraps (planar, box, cylinder), seams-based unwrap if time allows, UV editor panel, base colour
texture, textures in GLB. Needs a format decision (`SHARED.md` open question 3).

### M5: sculpt, touch, threads, offline

Sculpt mode (draw, smooth, grab, inflate, flatten) on fixed topology with per-leaf GPU updates; decimate;
touch and pen gestures; move subdivision, boolean and export to a Web Worker; service worker and OPFS autosave.

## 4. Architecture

```
mesh-rust/
  Cargo.toml                 workspace; [profile.release] opt-level = "s", lto = true, codegen-units = 1
  deny.toml                  licence allow-list for cargo-deny (from M1)
  fixtures/                  .pmesh + expected.json, local copies of the shared fixtures
  crates/
    pmesh-core/              no web, no GPU, no egui. Builds natively and for wasm32.
      src/
        math.rs              thin helpers over glam
        data.rs              MeshData: compact face-vertex arrays (the SHARED.md mesh, in memory)
        edit/                EditMesh kernel: verts, edges, loops, faces; cycles; Euler operators
          mod.rs  keys.rs  cycles.rs  euler.rs  validate.rs  convert.rs
        ops/                 editing operators built on Euler operators (translate, delete, extrude, ...)
        select.rs            selection sets and select-mode conversions
        measure.rs           closedness, area, volume, bounds
        primitives.rs        cube; later plane, cylinder, sphere, cone, torus
        triangulate.rs       display and export triangulation
        modifiers/           one file per modifier + eval.rs (stack evaluation, cache)
        doc.rs               Document, Object, Material, ids, transforms
        undo.rs              snapshot history
        pick.rs              ray casts, later BVH
        io/                  pmesh.rs  glb.rs  stl.rs  obj.rs  gltf_import.rs  cad.rs
        render_data.rs       builds vertex/index buffers for the viewport (plain Vec<f32>/Vec<u32>)
    pmesh-app/               eframe application (wasm32 first; also runs natively for debugging)
      index.html  Trunk.toml
      src/
        main.rs              entry points for web and native
        app.rs               App state, frame loop, panels
        viewport/            camera.rs  renderer_gl.rs (glow)  overlays.rs  gizmo.rs
        input/               keymap.rs  modal.rs (grab/rotate/scale state machine)  pointer.rs
        tools/               one file per interactive tool; each calls pmesh-core ops
        files.rs             open/save/export through web-sys (input element, Blob, anchor download)
        selftest.rs          scripted scenario behind ?selftest=1
```

Rules

- `pmesh-core` never depends on `pmesh-app`, `web-sys`, `egui` or a GPU API. It hands the app plain arrays.
- All document mutation goes through `pmesh-core` operators that take `&mut Document` and return a
  `Result`. The app never edits kernel storage directly. This keeps undo and tests honest.
- Rendering sits behind a small trait (`ViewportRenderer`: `upload(&RenderData)`, `draw(&Camera, ...)`), so a
  wgpu backend can be added later without touching the core.
- Single-threaded until M5. Long operations run synchronously with a busy indicator.

## 5. Decisions

### 5.1 Mesh core: own radial-edge kernel on slotmap, plus a compact array form

Decision. Write the editing kernel in this project, modelled on the *design* described in Blender's public
BMesh documentation (a radial-edge structure): four element kinds (vert, edge, loop, face) and three cycles
(disk: edges around a vertex; loop: corners around a face; radial: faces around an edge). Elements live in
`slotmap` arenas and refer to each other by generational keys, not pointers. A second, compact form
(`MeshData`: positions, face counts, corner indices, attribute arrays) is used for files, undo snapshots,
modifier input and output, and GPU upload. Conversion both ways is O(n) and order-preserving.

Why

- The requirement is quads, n-gons, wire edges and non-manifold cases. The radial-edge design represents
  all of them; BMesh's documentation says so explicitly.
- Local topology edits (extrude, loop cut, bevel) need persistent adjacency.
- Generational keys make stale handles detectable, which matters for selection sets and undo.
- Modifiers are whole-mesh array transforms and do not need the linked structure, so they take `MeshData`.

Rejected

| Alternative | Why not |
|---|---|
| Plain half-edge mesh | An edge can have at most two faces; wire edges and non-manifold results of ordinary edits (extrude an edge, duplicate a face) cannot be stored. |
| Existing crates (`hedge`, `half_edge_mesh`, `plexus`, `lox`, `tri-mesh`) | Abandoned, stale or triangle-only; n-gon support unconfirmed. |
| Face-vertex arrays as the only structure | Every topological query rebuilds adjacency; fine for modifiers, poor for interactive tools. Kept as the second form. |
| Binding OpenMesh or OpenSubdiv (C++) | C++ on `wasm32-unknown-unknown` needs a second toolchain; contradicts the pure-Rust build. |
| Porting BMesh code | GPL. Not compatible with the chosen licence. |
| Persistent (structural-sharing) collections for the kernel | `im` is stale and MPL; adds indirection on every access. Undo is solved with snapshots instead. |

Cost accepted: the kernel is the largest piece of original code and the main schedule risk. It is contained
by a strict validator (section 11) that runs after every operator in debug builds and in property tests.

### 5.2 Rendering: WebGL2 through eframe's glow backend

Decision. `eframe` with the `glow` feature; the viewport is drawn inside an `egui::PaintCallback` using
`egui_glow::CallbackFn`, as egui's own `custom3d_glow` demo does. Use the re-exported `egui_glow::glow`
(egui 0.38.1 pins glow 0.17); do not add a second glow version.

Why: WebGL2 is in every target browser. WebGPU is not in stable Firefox on Linux, and in Chrome on Linux it
depends on the GPU, so a WebGPU-only build could fail on the development machine itself. eframe's manifest
says the glow backend gives a smaller binary than wgpu. WebGL2 also has synchronous `read_pixels`, which the
self-test uses.

Rejected: eframe + wgpu with WebGL fallback (runner-up; bigger binary, shaders translated on the fallback
path, adopt it later if WebGPU compute is wanted); raw `web-sys` WebGL2 without egui (all UI by hand);
`three-d` (scene abstraction not needed); Bevy (engine weight); `rend3` (unmaintained).

### 5.3 UI: egui (immediate mode) for everything in M0..M3

Why: one language, one build, panels and numeric fields are quick to write, and it is the most used Rust UI
on the web. Known costs: weak accessibility on the web (experimental screen reader only), canvas text input
instead of native fields, uncertain touch and IME quality **(unverified)**. If M5 shows touch to be poor, the
fallback is an HTML/CSS shell over the same core; the core/app split in section 4 is what keeps that open.

### 5.4 Undo: snapshots of `MeshData`, shared by reference

On every committed operator the edited object's `MeshData` is stored in the history. Arrays are held in
`Arc`, so an operation that only moves vertices shares topology and attribute arrays with the previous
state. Document-level changes (objects, modifiers, materials) snapshot the small document structure. The
history has a byte budget (section 10) and drops the oldest entries first.

Rejected: inverse commands per operator (every operator needs a correct inverse; a class of bugs that
snapshots cannot have); persistent data structures (see 5.1).

### 5.5 Booleans: `manifold-rust`, behind a cargo feature, from M3

Apache-2.0, pure Rust, single-threaded on WASM. Input is triangulated first; output triangles optionally get
coplanar faces merged back into n-gons. The crate brings `clipper2-rust` (BSL-1.0) and `dashu` crates.
The crate named `manifold` is a different project and must not be used. Whether it compiles for wasm32 in
this workspace is **unverified**; M3 begins with a one-day spike (section 12, risk 2).

### 5.6 Subdivision, triangulation, picking: written here

- Catmull-Clark and simple subdivision: implemented in `pmesh-core` to the rules in `SHARED.md` 5.1. No
  suitable pure-Rust crate was found.
- Triangulation: quads split on the shorter diagonal, n-gons projected to their best-fit plane and passed
  to `earcut` (M1). M0 uses a fan, which is correct for the cube's quads.
- Picking: CPU. M0 uses brute force (ray against triangles, screen distance for vertices). M1 adds a BVH,
  written here or `obvhs` after a trial.

### 5.7 Files: JSON document, hand-written GLB and STL writers

`serde` + `serde_json` for `.pmesh`. The GLB writer is small (JSON chunk + one BIN chunk) and is written
directly, so the track does not depend on `gltf-json`, whose last release was in 2024. glTF *import* (M2)
may use the `gltf` crate if it builds for wasm32 **(unverified)**.

## 6. Data model

### 6.1 Compact form

```
MeshData {
  positions:     Arc<Vec<[f32; 3]>>
  face_counts:   Arc<Vec<u32>>
  face_verts:    Arc<Vec<u32>>
  face_material: Option<Arc<Vec<u16>>>
  face_smooth:   Option<Arc<Vec<bool>>>
  edges:         sparse { verts: Vec<[u32; 2]>, crease, sharp, seam }
  uv:            Option<Arc<Vec<[f32; 2]>>>      // per corner
  color:         Option<Arc<Vec<[f32; 4]>>>      // per corner
  material_slots: Vec<MaterialId>
}
```

Field for field the mesh of `SHARED.md` 3.2. Measures (volume, area) are accumulated in `f64`.

### 6.2 Editing kernel

```
EditMesh { verts: SlotMap<VertKey, Vert>, edges: SlotMap<EdgeKey, Edge>,
           loops: SlotMap<LoopKey, Loop>, faces: SlotMap<FaceKey, Face>, attributes... }

Vert { co: Vec3, edge: Option<EdgeKey>, flags }                      // one edge of its disk cycle
Edge { v: [VertKey; 2], disk: [DiskLink; 2], l: Option<LoopKey>,     // one loop of its radial cycle
       crease: f32, flags (sharp, seam, select, hide) }
Loop { v: VertKey, e: EdgeKey, f: FaceKey, next, prev: LoopKey,      // face boundary cycle
       radial_next, radial_prev: LoopKey, uv, color }
Face { l_first: LoopKey, len: u32, material: u16, flags (smooth, select, hide) }
DiskLink { next: EdgeKey, prev: EdgeKey }
```

Invariants (the validator checks all of them):

1. Every key stored in an element resolves.
2. For each loop `l`: `l.e` joins `l.v` and `l.next.v`; `l.next.prev == l`; all loops of a face cycle carry
   that face; the cycle length equals `face.len` and is at least 3; no vertex repeats in a face.
3. Each edge's radial cycle is closed and contains exactly the loops whose `e` is that edge.
4. Each vertex's disk cycle is closed and contains exactly the edges that use the vertex.
5. No two edges join the same pair of vertices. `v[0] != v[1]`.
6. Counts agree: the number of loops equals the sum of face lengths.

Euler operators (the only code that touches links): `vert_create`, `edge_create`, `face_create`,
`face_kill`, `edge_kill`, `vert_kill`, `edge_split` (split edge, make vert), `face_split` (split face, make
edge), `join_faces`, `join_edges` (dissolve vert), `vert_splice` (merge two verts), `loop_reverse` (flip
face). M0 implements the first six; the rest arrive with the tools that need them in M1.

Conversion: `EditMesh::from_data(&MeshData)` and `to_data()` preserve vertex, face and corner order. Entering
edit mode builds the `EditMesh`; each committed operator writes `MeshData` back for undo and for the
modifier stack.

### 6.3 Document

`Document { name, materials, meshes, objects }` as in `SHARED.md` section 3, plus session-only state that is
not saved: active object, mode, selection, camera, undo history, evaluation cache.

Evaluation cache: per object, keyed by (base mesh version, modifier list version, versions of objects it
refers to). While a modal transform is running, the stack is re-evaluated each frame if the last evaluation
took under 8 ms, otherwise on release.

## 7. UI and interactions

### 7.1 Layout

Top bar (file menu, mode switch, select-mode buttons, shading toggle). Left tool column. Centre viewport.
Right side: outliner on top, properties below (object transform, modifiers, materials). Bottom status line
showing the active tool's key hints and the typed number during modal operations.

### 7.2 Navigation and keys

| Action | Mouse / keys | Notes |
|---|---|---|
| Orbit | middle drag, or Alt + left drag | turntable about Z; Alt variant for mice without a middle button |
| Pan | Shift + middle drag, or Shift + Alt + left drag | |
| Zoom | wheel, or Ctrl + middle drag | |
| Frame selection / all | `.` / Home | |
| Views | 1, 3, 7 on the numpad; 5 toggles orthographic | |
| Toggle edit mode | Tab | the viewport must have focus; egui's own focus traversal is disabled there |
| Select mode | 1, 2, 3 (vertex, edge, face) in edit mode | |
| Select | left click; Shift adds; `A` all; Alt+A none; `B` box (M1); Alt+click loop (M1); `L` linked (M1) | |
| Grab / rotate / scale | `G`, `R`, `S`, then optional `X`/`Y`/`Z` (Shift+axis = plane), digits, Enter/click to confirm, Esc/right click to cancel | |
| Extrude, inset, loop cut, bevel | `E`, `I`, Ctrl+R, Ctrl+B (M1/M3) | |
| Delete | `X` or Delete, then a small menu (vertices, edges, faces, dissolve) | |
| Undo / redo | Ctrl+Z / Ctrl+Shift+Z | |
| Save / open | Ctrl+S / Ctrl+O | `preventDefault` on these |

Browser constraints: some shortcuts belong to the browser and cannot be taken over (Ctrl+W, Ctrl+N, Ctrl+T)
**(unverified, assumed)**, so no tool is bound to them and every action is also reachable from a button or
menu. Pointer lock (Chrome 37+, Firefox 50+) is used, when granted, for unbounded modal drags; without it the
drag is clamped to the window. Keys follow Blender where that is free of conflict, because that is what the
audience knows.

### 7.3 Operators and modal tools

An operator is a pure core function: `fn(&mut Document, &Params) -> Result<OpReport, OpError>`. An
interactive tool is a small state machine in the app: `start` (take a snapshot), `update(params)` (restore
the snapshot, run the operator again with new parameters), `confirm` (push to undo), `cancel` (restore).
After confirm, the last operator's parameters stay editable in a panel ("adjust last operation"), which
re-runs it from the same snapshot.

### 7.4 Viewport drawing

- Solid pass: triangulated faces, flat or smooth normals, one studio light plus ambient, material base
  colour. Polygon offset so overlays do not z-fight.
- Overlay pass in edit mode: edges as screen-space quads (two triangles per edge, expanded in the vertex
  shader, since wide lines are not portable), vertices as point quads, selected elements highlighted,
  selected faces tinted.
- Grid and axes on the XY plane (Z up). Small axis gizmo in the corner.
- Buffers are rebuilt from `render_data.rs` only when the evaluated mesh or the selection changes.

## 8. Import and export

| Format | Direction | Milestone | Notes |
|---|---|---|---|
| `.pmesh` | read, write | M0 | `SHARED.md`. The native format. |
| glTF 2.0 `.glb` | write | M0 | Triangulated; metres, +Y up; one primitive per material; normals written; rules in `SHARED.md` section 8. M0 writes positions, normals and one default material. |
| binary STL | write | M0 | Triangles of the evaluated mesh, millimetres, Z up: the same convention as the CAD spec. |
| OBJ | read, write | M1 | Keeps quads and n-gons. Own reader and writer (the format is line-based and small). |
| glTF 2.0 `.glb` / `.gltf` | read | M2 | Triangles only; materials mapped; optional reopening of an embedded `.pmesh`. |
| pocketcad CAD `.json` | read | M3 | Below. |

Browser file access: `<input type="file">` for opening and a Blob with a temporary download link for saving,
in every browser. In Chrome the File System Access pickers (Chrome 86+; not in Firefox or Safari) may be
added later so that Save overwrites in place. Autosave to OPFS (Chrome 86, Firefox 111, Safari 15.2) in M5.

### CAD import

1. Parse and validate the CAD document by the rules of `../SPEC.md` (unknown type, missing or later input,
   duplicate id, size <= 0, segments < 3, non-finite number, polygon with fewer than 3 points are errors).
2. Evaluate features in order into closed triangle meshes: box, cylinder, sphere and extrude are built
   directly in `io/cad.rs` to the spec's placement rules; transform rotates about X, then Y, then Z, then
   translates; union, subtract and intersect call `manifold-rust`.
3. The result of `root` becomes the base mesh of an object with `data.type = "cad"`, holding the original
   document unchanged (linked import), or is converted to an editable mesh on request, with an optional
   pass that merges coplanar triangles into n-gons.
4. No unit or axis conversion is needed: both formats use millimetres, Z up, counter-clockwise faces.
5. This module is tested against the CAD track's `fixtures/` with the CAD conformance rule (closed; volume
   and bounding box within 1e-3 relative).

Without the `boolean` cargo feature, CAD documents that contain boolean features load as a placeholder with
a clear message; documents without booleans still import.

## 9. Dependencies and licences

App licence: `MIT OR Apache-2.0`. Versions and licences below were read from crates.io on 2026-12-26
(`RESEARCH.md`). Only **direct** dependencies are listed; the transitive tree has not been audited
**(unverified)** and `cargo deny check licenses` must pass before M1 is tagged.

| Crate | Version | Licence | Used from | Purpose |
|---|---|---|---|---|
| glam | 0.34.4 | MIT OR Apache-2.0 | M0 | vectors and matrices |
| slotmap | 1.1.1 | Zlib | M0 | generational element storage |
| serde | 1.0.230 | MIT OR Apache-2.0 | M0 | document (de)serialisation |
| serde_json | 1.0.157 | MIT OR Apache-2.0 | M0 | `.pmesh`, GLB JSON chunk |
| eframe | 0.38.1 | MIT OR Apache-2.0 | M0 | app shell, web integration |
| egui | 0.38.1 | MIT OR Apache-2.0 | M0 | UI |
| egui_glow (re-exports glow 0.17) | 0.38.1 | MIT OR Apache-2.0 (glow: MIT OR Apache-2.0 OR Zlib) | M0 | WebGL2 drawing |
| wasm-bindgen | pinned =0.2.130 | MIT OR Apache-2.0 | M0 | JS interop |
| wasm-bindgen-futures | 0.4.80 (requires wasm-bindgen =0.2.130) | MIT OR Apache-2.0 | M0 | async file reads |
| web-sys, js-sys | 0.3.107 (require wasm-bindgen =0.2.130) | MIT OR Apache-2.0 | M0 | DOM, File, Blob |
| log | 0.4.35 | MIT OR Apache-2.0 | M0 | logging |
| proptest (dev) | 1.12.0 | MIT OR Apache-2.0 | M0 | property tests |
| earcut | 0.4.13 | MIT OR Apache-2.0 | M1 | n-gon triangulation |
| criterion (dev) | 0.8.2 | Apache-2.0 OR MIT | M1 | benchmarks |
| obvhs (candidate) | 0.4.0 | MIT OR Apache-2.0 | M1 | BVH, if not written here |
| gltf (candidate) | 1.4.1 | MIT OR Apache-2.0 | M2 | glTF import |
| manifold-rust (feature `boolean`) | 0.19.10 | Apache-2.0 | M3 | booleans |
| ... clipper2-rust (via manifold-rust) | 2.0.4 | BSL-1.0 | M3 | |
| ... dashu-int, dashu-ratio (via manifold-rust) | ^0.5.1 required | MIT OR Apache-2.0 | M3 | |
| ... num-traits, rustc-hash (via manifold-rust) | 0.2.19, 2.1.5 | MIT OR Apache-2.0 | M3 | |
| image (candidate) | 0.25.10 | MIT OR Apache-2.0 | M4 | texture decode |

Tools (not linked into the app): trunk 0.22.3 (installed), wasm-bindgen CLI 0.2.130 and wasm-opt
version_131 (in Trunk's cache), cargo-deny 0.22.3 and cargo-about 0.9.3 (MIT OR Apache-2.0, to be installed
when M1 starts), Khronos glTF-Validator (Apache-2.0, optional).

Fonts: egui's bundled default fonts come with the `default_fonts` feature; their licences must be included
in the third-party notice generated by cargo-about **(licence text not read)**.

Policy for `deny.toml`: allow MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, BSL-1.0, Unicode
licences, 0BSD, OFL-1.1 (fonts). MPL-2.0 only by a named exception after review. Deny GPL, AGPL, LGPL.

## 10. Performance targets

These are targets to design against. None is a measurement; all get measured on the development machine
from M0 on and adjusted with evidence.

| Area | Target |
|---|---|
| Download | M0 `.wasm` after wasm-opt and brotli: at most 2.5 MB. If M0 misses it, record the real figure and re-baseline. |
| Start | Interactive within 2 s on a warm cache |
| Viewport | 60 frames per second while orbiting a mesh of 200 000 triangles; 30 at 1 000 000 |
| Picking | Under 4 ms per click at 100 000 faces (M1, with BVH) |
| Local edits | Extrude, inset, loop cut on a 50 000-face mesh: under 50 ms including buffer rebuild |
| Modal transform | 60 updates per second with 10 000 selected vertices |
| Subdivision | Catmull-Clark, one level on 100 000 quads: under 150 ms |
| Mirror, array | 100 000 faces: under 30 ms |
| Boolean | Two 10 000-triangle solids: under 1 s, single-threaded |
| Save / load | 100 000-face `.pmesh`: under 300 ms each way |
| Undo memory | History capped at 256 MB; a transform-only step costs positions only |
| Total memory | Under 1 GB for a 1 000 000-triangle scene |

## 11. Test plan and acceptance criteria

### Layers

1. **Core unit tests** (`cargo test -p pmesh-core`, native). Every Euler operator and editing operator is
   followed by `validate()`.
2. **Property tests** (proptest): random sequences of Euler operators keep the kernel valid; `from_data`
   then `to_data` is the identity; save then load is the identity; undo after any operator restores the
   previous `MeshData` exactly; closed stays closed under translate, mirror and subdivision.
3. **Fixture conformance**: the `SHARED.md` section 9 fixtures and, from M3, the CAD fixtures. Expected
   values are analytic.
4. **Export checks**: the GLB is re-parsed by a test-side reader (header, chunk lengths, 4-byte alignment,
   accessor counts and bounds); STL triangle count and size (84 + 50 n bytes). Optionally the Khronos
   glTF-Validator.
5. **Browser smoke test**: the page at `?selftest=1` runs a fixed script inside the WASM app and writes a
   JSON result into `document.title` and a `data-selftest` attribute on `<body>`. A shell script serves
   `dist/` and reads the result with headless Chrome (`--headless=new --dump-dom`) and with Firefox through
   the installed `geckodriver`. Whether headless Chrome gives a WebGL2 context here is **unverified**; if it
   does not, Chrome is checked by hand with the same page and Firefox carries the automated run.
6. **Benchmarks** (criterion, from M1) for the rows of section 10 that concern the core.
7. **Licence check**: `cargo deny check licenses` from M1.

`wasm-bindgen-test` is not used: its runner is not on this machine and installing tools is outside M0. The
self-test page covers "does the core behave the same when compiled to WASM".

### Acceptance criteria

**M0** (all must hold)

1. `cargo test -p pmesh-core` passes natively. It includes at least:
   - cube: 8 vertices, 12 edges, 6 faces, closed, volume = x*y*z and bounding box exact for a 20 x 30 x 40 cube;
   - kernel validator passes after construction, after translating vertices and after deleting a face;
     after deleting one face the mesh reports 4 boundary edges and is not closed;
   - `MeshData -> EditMesh -> MeshData` is identical for the cube and for a hand-written mesh with a
     pentagon, a wire edge and three faces on one edge;
   - save then load gives an equal document; the five invalid files of `SHARED.md` section 6 used in the
     test are rejected with a message;
   - moving the top face of the cube by +10 in Z changes the volume to x*y*(z+10) within 1e-6 relative;
     undo restores the exact previous arrays; redo reapplies;
   - GLB export of the cube: valid header and chunks, 12 triangles, positions in metres with Y up
     (bounding box 0.02 x 0.04 x 0.03 for the cube above), 24 vertices with flat normals;
   - STL export: 684 bytes, 12 triangles.
2. `trunk build --release` succeeds with the machine's toolchain and no extra installs.
3. In Chrome 158 and Firefox 156 on the development machine, by hand: the cube is visible; orbit, pan and
   zoom work; Tab enters edit mode; clicking selects a vertex; `G`, `Z`, `5`, Enter moves it 5 mm in Z;
   Ctrl+Z undoes; Save downloads a `.pmesh` that Open loads back; Export GLB downloads a file that the
   test-side reader (or the glTF-Validator) accepts.
4. `?selftest=1` reports `{"ok": true}` in Firefox through geckodriver. The script covers: build cube,
   select 4 top vertices, translate, undo, redo, serialise, parse, export GLB, re-check measures, draw one
   frame and read back a centre pixel that differs from the background colour.
5. The size of `dist/*.wasm` (raw and brotli) is written into `RESEARCH.md` as the first measured number.

**M1**

- Property tests over all twelve Euler operators run 10 000 cases without a validator failure.
- Extrude a cube face by h: closed, volume increases by face area * h. Inset then extrude inward: closed.
  Loop cut on a cube: 12 vertices, 20 edges, 10 faces, volume unchanged. Merge at centre of a face: counts
  as derived by hand. Dissolve the loop cut edges: back to 8/12/6.
- Primitives: cylinder and sphere match the CAD spec's shapes (a cylinder with `segments` sides is a regular
  prism; volume = area of the regular polygon * h).
- OBJ round trip keeps an n-gon prism's face sizes.
- Picking returns the same element as brute force on 1 000 random rays.
- `cargo deny check licenses` passes.

**M2**

- All `SHARED.md` core-modifier fixtures pass (counts exact; measures within 1e-3 relative).
- Catmull-Clark level 1 on the cube gives the hand-derived positions; level 3 stays closed and its volume
  decreases monotonically with level.
- Reordering mirror and subdivision changes the result as expected by a fixture; disabling a modifier
  restores the previous evaluated mesh; "apply" makes the base mesh equal to the evaluated mesh.
- A `.glb` exported with two materials re-imports with two materials and the same triangle count.

**M3**

- The boolean spike builds for wasm32 and runs union, subtract and intersect of two boxes in the browser.
- Every CAD fixture in `../fixtures/` (when the CAD tracks publish them) passes the CAD conformance rule.
- Boolean invariants from `SHARED.md` hold on box/box, box/cylinder and sphere/sphere cases with analytic
  volumes.
- Bevel of all cube edges, 1 segment: closed, 24 vertices, 26 faces.

**M4**: box-projection UVs of the cube lie in 0..1 and survive save/load and GLB export (TEXCOORD_0 present,
v flipped). A textured cube renders the right texel at the centre of a face in the self-test.

**M5**: a sculpt stroke on a 200 000-triangle sphere updates within the frame budget of section 10; the app
loads with the network disabled after the first visit; a boolean of two 10 000-triangle solids does not
freeze the UI.

## 12. Risks

| # | Risk | Likelihood | Effect | Response |
|---|---|---|---|---|
| 1 | Own mesh kernel has subtle topology bugs | high | corrupt documents | Validator after every operator in debug and tests; property tests; all edits through twelve Euler operators only |
| 2 | `manifold-rust` does not build or is too slow or large on wasm32 | medium | no booleans, no CAD import of boolean features | One-day spike at the start of M3, behind a cargo feature; fallbacks: `boolmesh` (MPL-2.0, needs a licence decision), or ship without booleans |
| 3 | WASM size far above target | medium | slow first load | Measure at M0; `opt-level = "s"`, LTO, wasm-opt; trim eframe features; lazy-load the boolean module if needed |
| 4 | egui limits: touch, text input, accessibility | medium | weak on tablets | Keep core/app split; decide at M5 whether to add an HTML shell |
| 5 | Version drift: egui pins glow 0.17, wgpu 30; wasm-bindgen CLI must match the crate | medium | build breaks | Commit `Cargo.lock`; pin wasm-bindgen; use re-exported glow |
| 6 | WebGL2 unavailable in headless Chrome | medium | Chrome smoke test not automated | Firefox via geckodriver; manual Chrome checklist |
| 7 | Bevel and knife are much harder than estimated | high | M3 slips | They are last in M3 and can move to a later milestone without blocking booleans or CAD import |
| 8 | Shared format changes during reconciliation | high | rework of `doc.rs` and `io/pmesh.rs` | The format layer is isolated; `MeshData` already matches the USD-like layout most proposals will share |
| 9 | Single thread: long subdivision or boolean freezes the tab | medium | poor feel on big meshes | Level caps, evaluate on release when slow, worker in M5 |
| 10 | A transitive dependency has an unacceptable licence | low | must replace a crate | cargo-deny from M1 |
| 11 | Accidental use of Blender code or manual text | low | licence violation | Contributor rule in section 1; reviews check for it |
| 12 | Single-precision positions too coarse for CAD-sized models | low | visible error on very large models | Measures in f64; revisit `SHARED.md` open question 5 |

## 13. Option: reusing the Rust core on the phones

This is an option for the owner, not a plan. The swift and kotlin tracks are specified as native apps.

- What would be shared: `pmesh-core` only (kernel, operators, modifiers, file formats, evaluation). It has
  no browser or GPU dependency by construction. UI and rendering stay native (Metal / SwiftUI, GLES or
  Vulkan / Compose).
- How: build the core as a static library for `aarch64-apple-ios`, `aarch64-apple-ios-sim` and the Android
  targets (all Tier 2 without host tools). Expose a small command-style API (open document, run operator
  with JSON parameters, get evaluated buffers) either with Mozilla UniFFI (0.33.0, MPL-2.0, generates Swift
  and Kotlin, pre-1.0) or with a hand-written C ABI. Large vertex buffers should cross as pointer + length
  rather than through generated value types.
- Precedent: Mozilla application-services, Matrix Rust SDK, Bitwarden SDK and Signal libsignal all ship one
  Rust core to both platforms.
- For: one implementation of the hardest code (kernel, subdivision, booleans); identical results on three of
  the four mesh tracks; conformance for free.
- Against: it removes the independence that makes the four tracks a cross-check on the format; iOS builds
  need a Mac with Xcode **(unverified, widely stated)**; buffer copies, binary size and build complexity are
  all **unverified**; debugging across the boundary is harder; UniFFI's own licence is MPL-2.0 (a build tool
  and generated glue, to be reviewed).
- A cheaper variant: load the WASM build in a WebView. Graphics support inside WKWebView and Android WebView
  was not checked **(unverified)**, and the result would not be a native app.
- What this spec does to keep the option open at no cost: the core/app split, no global state in the core, a
  serialisable operator-parameter type for every operator.

## 14. Order of work inside M0 (suggested)

1. Workspace, `pmesh-app` hello window through Trunk (settles features and the wasm-bindgen pin).
2. `MeshData`, cube, measures, tests.
3. Kernel: storage, six Euler operators, validator, conversion, tests.
4. `.pmesh` read/write and rejection tests.
5. Renderer: solid pass, camera, then overlays.
6. Picking, selection, grab tool, delete, undo.
7. GLB and STL writers with tests; file open/save in the browser.
8. Self-test page and script; record sizes.

## 15. Unverified items this spec leans on

1. `manifold-rust` builds and performs acceptably on wasm32 in this workspace (README claim only).
2. The eframe feature list for a glow-only web build.
3. Every size and speed figure in section 10 (targets, not measurements).
4. WebGL2 in headless Chrome on the development machine.
5. Browser-reserved shortcuts list; egui touch and IME behaviour on the web.
6. Transitive dependency licences; font licences; BSL-1.0 and MPL-2.0 readings are not legal advice.
7. The `gltf` crate on wasm32 (M2 import only).
8. Feature tiering rests on judgement, not on usage data.
9. The fractional-crease rule in `SHARED.md` is this track's own, not Blender's.
10. All costs of the phone FFI option.

## 16. Open questions for the owner

1. Licence: is `MIT OR Apache-2.0` right for all eight tracks? (Choosing GPL instead would permit porting
   Blender code but would bind every track that shares code.)
2. Is WebGL2-first acceptable, with WebGPU as a later backend, or is WebGPU a goal in itself?
3. Should the mesh tracks stay independent implementations, or should the phones reuse `pmesh-core`
   (section 13)?
4. Is CAD import expected on every mesh track, or only where a boolean engine exists? (`SHARED.md` makes it
   an optional profile.)
5. Sculpting: is fixed-topology sculpting in M5 enough, or is it a headline feature that should come earlier?
6. Who owns the shared mesh fixtures, and where do they live (`SHARED.md` section 9 suggests a top-level
   `mesh-fixtures/`)?
7. Hosting: any static host works. Is a host that can send COOP/COEP headers available, which would allow
   threads later?
8. May the implementation phase install cargo-deny, cargo-about and a browser test driver?
