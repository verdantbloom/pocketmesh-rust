# mesh-rust: research findings

Date of all lookups: 2026-12-26. Track: Blender-style mesh modeler, Rust to WASM, in the browser.

How to read this file:

- **[V]** = the track lead read it in a primary source on this date (URL given).
- **[S]** = reported by a research subagent with a source URL, not re-read by the lead.
- **[U]** = unverified: background knowledge, an estimate, or a fetch that failed. Nothing in SPEC.md may
  depend on a [U] item without saying so.

Five research subagents ran in parallel (model option `sonnet`): Blender feature subset; mesh core, booleans,
subdivision and undo; web rendering and UI; prior art, licences, formats and testing; shared format and
phone FFI. Their coverage was uneven. The Blender-feature agent fetched only two manual pages, and the
shared-format agent was rate-limited on several pages. The lead re-checked every claim the design rests on.

## 1. Local toolchain (checked on this machine)

| Item | Finding | Tag |
|---|---|---|
| rustc / cargo | 1.100.1 | [V] `rustc --version`, `cargo --version` |
| trunk | 0.22.3 | [V] `trunk --version` |
| Trunk tool cache | `~/.cache/trunk/` holds `wasm-bindgen-0.2.130` (the `wasm-bindgen` binary only) and `wasm-opt-version_131` | [V] `ls` |
| wasm-bindgen-test-runner | not present anywhere; it is not in the Trunk cache | [V] `ls` |
| wasm-pack, wasm-bindgen on PATH | absent | [V] `which` |
| Browsers | Google Chrome 158.0.8127.36, Firefox 156.0.1 | [V] `--version` |
| WebDriver | `geckodriver` at `/snap/bin/geckodriver`; no `chromedriver` | [V] `which` |
| Node | node 26.12.1 and npx present; Playwright is not installed | [V] |
| Cargo registry cache | has `slotmap-1.1.1`, `serde_json-1.0.157`, `glow-0.17.0`, `wasm-bindgen-0.2.130`; does **not** have `eframe`, `egui`, `egui_glow`, `earcut`, `gltf-json`, `manifold-rust` | [V] `ls ~/.cargo/registry/cache` |
| Disk | `/data` 195 GB free; `/home` 95% full (given) | [V] `df` |

Consequences: the first M0 build needs network access to crates.io. Pinning `wasm-bindgen = "=0.2.130"`
lets Trunk reuse the cached CLI and skip a GitHub download (see section 5). `CARGO_TARGET_DIR` must point at
`/data`.

## 2. Blender behaviour and feature subset

- Blender source is "GNU GPL Version 2 or later"; binaries are distributed as GPL v3 or later. [V]
  https://www.blender.org/about/license/
- The Blender manual is licensed CC-BY-SA v4; logos, source code and scripts in it are excluded. [V]
  https://docs.blender.org/manual/en/latest/copyright.html
- Blender developer docs are CC-BY-SA 4.0. [V] footer of https://developer.blender.org/docs/features/objects/mesh/bmesh/
- Mirror modifier: mirrors across the object origin on local X/Y/Z (several axes give 2, 4 or 8 copies), or
  across a Mirror Object. Per-axis Bisect and Flip, Merge with Merge Distance, Clipping (keeps vertices from
  crossing the plane in Edit Mode), Flip UV and UV offsets, vertex-group mirroring. [S]
  https://docs.blender.org/manual/en/latest/modeling/modifiers/generate/mirror.html
- Subdivision Surface modifier: Catmull-Clark and Simple modes; separate Viewport and Render levels; options
  Use Limit Surface, Quality, UV Smooth, Boundary Smooth (All / Keep Corners), Use Creases, Use Custom
  Normals; OpenSubdiv backend; Ctrl+1..5 adds or sets the level; Shift+E sets edge crease. [S]
  https://docs.blender.org/manual/en/latest/modeling/modifiers/generate/subdivision_surface.html
- Blender attribute domains and types (point, edge, face, corner; float, int, bool, 2D vector, colour,
  quaternion, 4x4 matrix, string...). [S]
  https://docs.blender.org/manual/en/latest/modeling/geometry_nodes/attributes_reference.html
- Feature inventory (modes, selection tools, G/R/S, extrude, inset, bevel, loop cut, knife, bridge, fill,
  merge, dissolve, modifiers list, sculpt, UV, materials, overlays, outliner). [U] From knowledge of Blender;
  index page to check against: https://docs.blender.org/manual/en/latest/modeling/index.html
- Usage evidence (surveys, hotkey studies, what Wings 3D / Blockbench / Nomad / SculptGL ship). [U] Nothing
  was fetched. The tier list in SPEC.md is the lead's judgement, not measured data.
- Hotkey conventions (Tab, 1/2/3, G/R/S + X/Y/Z + typed number, E, I, Ctrl+B, Ctrl+R, Alt+click loop). [U]
- Browser-reserved shortcuts (Ctrl+W, Ctrl+N, Ctrl+T cannot be overridden by a page). [U] Design assumes it.

## 3. Mesh core

### BMesh (design reference only, no code)

[V] https://developer.blender.org/docs/features/objects/mesh/bmesh/

- "BMesh is a non-manifold boundary representation... comparable to the Radial Edge Structure" (Weiler 1986).
- Four element kinds: verts, edges, loops (per-face-corner data: UVs, colours), faces.
- Three explicit cycles: disk cycle (edges around a vertex, independent of faces, so wire edges are
  first-class), loop cycle (corners around a face), radial cycle (faces around an edge).
- Features: persistent adjacency, locally modifiable topology, n-gons, "trivially represents any
  non-manifold condition including wire edges".
- Faces with holes are listed as future work, i.e. not supported.

### Rust crates looked at (versions and licences from the crates.io API, `https://crates.io/api/v1/crates/<name>`)

| Crate | Version | Licence | Last release | Verdict | Tag |
|---|---|---|---|---|---|
| slotmap | 1.1.1 | Zlib | 2025-12-06 | use (generational keys) | [V] |
| thunderdome | 0.6.1 | MIT OR Apache-2.0 | 2023-06 | alternative | [S] |
| tri-mesh | 0.6.1 | MIT | 2024-09 | triangles only [U] | [S] |
| hedge | 0.2.1 | MPL-2.0 | 2019 | abandoned | [S] |
| half_edge_mesh | 1.1.8 | MIT | 2018 | abandoned | [S] |
| plexus | 0.0.11 | MIT | 2019 | abandoned | [S] |
| lox | 0.1.1 | MIT/Apache-2.0 | 2023 | stale | [S] |
| truck-polymesh | 0.6.0 | Apache-2.0 | 2024-09 | CAD tessellation, not an editor mesh | [S] |
| baby_shark | 0.3.13 | MIT | 2026-12-26 | triangle processing; not evaluated further | [S] |

- Which of the half-edge crates support n-gons or non-manifold geometry. [U]
- No maintained Rust crate was found that offers an editable n-gon, non-manifold mesh. [S] (absence claim;
  the search was not exhaustive)

### Booleans

| Crate | Version | Licence | Notes | Tag |
|---|---|---|---|---|
| manifold-rust | 0.19.10 (2026-12-20), MSRV 1.77 | Apache-2.0 (Cargo.toml and LICENSE file) | "Pure Rust port of the Manifold 3D geometry library"; works on triangle meshes; second "robust" engine for non-manifold input, which requires **closed** input; "The WASM build is single-threaded; the `parallel` feature is native-only" | [V] https://raw.githubusercontent.com/larsbrubaker/manifold-rust/main/Cargo.toml , README.md, LICENSE |
| manifold (plain name) | 0.1.0 (2022-08-19) | MIT | unrelated: github.com/farshed/manifold | [V] crates.io API |
| boolmesh | 0.2.3 | MPL-2.0 | pure Rust; "Input meshes must be manifold" | [S] https://raw.githubusercontent.com/komietty/boolmesh/main/README.md |
| manifold3d | 0.5.1 | Apache-2.0 | FFI wrapper over C++; wasm32-unknown-unknown build [U] | [S] |
| csgrs | 0.20.1 | MIT | input requirements [U] | [S] |

manifold-rust normal dependencies (crates.io API, version 0.19.10): [V]

| Dependency | Requirement | Latest | Licence |
|---|---|---|---|
| clipper2-rust | ^2.0.0 | 2.0.4 | BSL-1.0 |
| dashu-int | ^0.5.1 | 0.6.4 | MIT OR Apache-2.0 |
| dashu-ratio | ^0.5.1 | 0.6.2 | MIT OR Apache-2.0 |
| num-traits | ^0.2 | 0.2.19 | MIT OR Apache-2.0 |
| rustc-hash | ^2.1 | 2.1.5 | Apache-2.0 OR MIT |
| rayon | ^1.10, optional (`parallel`) | not checked | not checked |

- The README quotes its own benchmark numbers against C++ Manifold. Not reproduced here and not relied on.
- Whether manifold-rust 0.19.10 from crates.io compiles for wasm32-unknown-unknown with rustc 1.100.1. [U]
  The README claims "clean WASM builds" and ships a browser demo; nobody on this track has built it.
- BSL-1.0 (Boost) is a permissive licence; compatibility with an MIT OR Apache-2.0 app is the lead's
  reading, not legal advice. [U]

### Subdivision, triangulation, BVH, math, undo

| Crate | Version | Licence | Notes | Tag |
|---|---|---|---|---|
| glam | 0.34.4 (2026-12-21), MSRV 1.85 | MIT OR Apache-2.0 | math | [V] |
| earcut | 0.4.13 (2026-12-24) | MIT OR Apache-2.0 | georust; only dependency is num-traits; category `no-std` | [V] https://raw.githubusercontent.com/georust/earcut/main/Cargo.toml |
| earcutr | 0.5.0 | ISC | alternative | [S] |
| i_triangle | 0.54.0 | MIT OR Apache-2.0 | alternative | [S] |
| obvhs | 0.4.0 (2026-10-05) | MIT OR Apache-2.0 | BVH | [V] |
| bvh | 0.13.0 (2026-10-12), MSRV 1.90 | MIT | BVH | [V] |
| meshopt | 0.7.0 | MIT OR Apache-2.0 | wraps vendored C++ via `cc`/`bindgen`; wasm32-unknown-unknown [U] | [S] https://raw.githubusercontent.com/gwihlidal/meshopt-rs/master/Cargo.toml |
| opensubdiv-petite | 0.3.1 | Apache-2.0 (wrapper) | wraps C++ OpenSubdiv; wasm [U] | [S] |
| im | 15.1.0 | MPL-2.0+ | 2022, stale | [S] |
| rpds | 1.2.1 | MIT | persistent structures | [S] |
| nalgebra | 0.35.0 | Apache-2.0 | heavier | [S] |
| cgmath | 0.18.0 | Apache-2.0 | 2021, dead | [S] |

- No pure-Rust Catmull-Clark crate was verified. [S]
- OpenSubdiv crease semantics (how fractional sharpness decays per level). [U] Not read. SHARED.md
  therefore defines its own crease rule and says so.
- Blender edit-mesh undo uses `BLI_array_store`. [S] (grep hits in
  https://projects.blender.org/blender/blender/raw/branch/main/source/blender/editors/mesh/editmesh_undo.cc);
  that it deduplicates chunks is [U].
- Blender PBVH and SculptGL internals. [U]
- glam SIMD on wasm32 (`simd128`). [U]
- Effort estimates for writing Catmull-Clark, decimate, bevel. [U] They are guesses.

## 4. Rendering and UI

### WebGPU and WebGL2 availability

[V] https://github.com/gpuweb/gpuweb/wiki/Implementation-Status (page edited 2026-10-02)

| Browser | WebGPU in stable |
|---|---|
| Chromium on Mac, Windows x86/x64, ChromeOS | 113 |
| Chromium on Android | ARM/Qualcomm/Intel on Android 12+: 121; others TBD |
| Chromium on Linux | Intel Gen12+: 144; NVIDIA (driver 535.183.01+) on Wayland: 147; others behind a flag |
| Firefox on Windows | 141 |
| Firefox on Mac (Apple Silicon) | 145 on macOS 26+, 147 on all macOS |
| Firefox on Linux, Mac (other) | Nightly only; "Mozilla expects to ship on Linux in 2026" |
| Firefox on Android | behind a flag |
| Safari macOS / iOS / iPadOS / visionOS | 26 |

- WebGL2 (`WebGL2RenderingContext`): Chrome 56, Firefox 51, Safari 15. [V]
  https://raw.githubusercontent.com/mdn/browser-compat-data/main/api/WebGL2RenderingContext.json
- Conclusion: on this Linux machine, Firefox 156 stable has no WebGPU, and Chrome's depends on the GPU. A
  WebGL2 path is required. The wiki is three months old; a Linux Firefox release since then is possible. [U]
- Whether headless Chrome 158 on this machine gives a WebGL2 context (GPU or SwiftShader). [U] Must be
  tried at M0.

### egui / eframe

- eframe, egui, egui_glow, egui_kittest 0.38.1 (2026-12-15), MIT OR Apache-2.0, MSRV 1.95. [V] crates.io API
- eframe default features include `wgpu`; the `glow` feature paints through `egui_glow`. Comment in the
  manifest: "Switching from `wgpu (the default)` to `glow` can significantly reduce your binary size
  (including the .wasm of a web app). See https://github.com/emilk/egui/issues/5889". "By default, eframe
  will prefer WebGPU over WebGL". [V] https://raw.githubusercontent.com/emilk/egui/0.38.1/crates/eframe/Cargo.toml
- eframe has a WebGL painter for the web: `crates/eframe/src/web/web_painter_glow.rs` exists at tag 0.38.1. [V]
- Custom 3D inside an egui panel with glow: `egui_glow::CallbackFn::new(move |_info, painter| ...)` wrapped
  in `egui::PaintCallback`, with `glow::HasContext` calls. [V]
  https://raw.githubusercontent.com/emilk/egui/0.38.1/crates/egui_demo_app/src/apps/custom3d_glow.rs
- The egui 0.38.1 workspace pins `glow = "0.17.0"` ("Can't update to 0.18: wgpu 30's wgpu-hal pins glow
  0.17"), `wgpu = "30.0"`, `wasm-bindgen = "0.2.126"`, `web-sys = "0.3.103"`, `winit = "0.30.13"`. [V]
  https://raw.githubusercontent.com/emilk/egui/0.38.1/Cargo.toml
  Consequence: use the re-export `egui_glow::glow`, do not add a separate `glow` dependency.
- eframe_template: `edition = "2024"`, `rust-version = "1.95"`, `eframe = "0.38.0"`, web-only dependencies
  `wasm-bindgen-futures` and `web-sys`, `[profile.release] opt-level = 2`; index.html has
  `<link data-trunk rel="rust" data-wasm-opt="2" .../>` and `<canvas id="the_canvas_id">`; Trunk.toml is
  `[build] filehash = false`; toolchain file lists target `wasm32-unknown-unknown`. [V]
  https://raw.githubusercontent.com/emilk/eframe_template/main/Cargo.toml (and index.html, Trunk.toml, rust-toolchain)
- egui accessibility on the web is an "experimental built-in screen reader" (feature `web_screen_reader`
  uses SpeechSynthesis). [V] eframe Cargo.toml; README wording [S]
- egui IME and touch behaviour on the web. [U]
- The exact minimal eframe feature list that builds for wasm32 with `default-features = false`. [U]
  Starting point: `["glow", "default_fonts"]`. First task of M0.

### Other stacks

| Crate | Version | Licence | Note | Tag |
|---|---|---|---|---|
| wgpu | 31.0.1 (2026-12-05), MSRV 1.87 | MIT OR Apache-2.0 | WebGPU, and WebGL2 with the `webgl` feature ("Downlevel/Best Effort") | [V] version/licence; [S] README wording |
| glow | 0.18.0 (2026-07-09) | MIT OR Apache-2.0 OR Zlib | GL / WebGL2 wrapper | [V] |
| three-d | 0.19.0 (2026-04-17) | MIT | WebGL2 renderer | [V] |
| bevy | 0.20.1 | not checked | heavy for a modeler | [S] |
| rend3 | 0.3.0 (2022-02-12) | MIT OR Apache-2.0 OR Zlib | unmaintained | [S] |
| kiss3d | 0.47.0 | BSD-3-Clause | demo-oriented | [S] |
| Fyrox, iced, Dioxus, Leptos, Yew, Slint, miniquad | various | not checked | not evaluated in depth | [S]/[U] |

- All WASM binary sizes for any stack. [U] No published byte counts were found. SPEC.md states a budget to
  be measured at M0, not a known size.
- wgpu WebGL2 downlevel limits in detail. [U]
- Picking by ID buffer versus CPU ray cast, instanced quads for wide lines. [U] Design knowledge, no source.

### Browser APIs

[V] https://github.com/mdn/browser-compat-data (files `api/Window.json`, `api/StorageManager.json`, `api/Element.json`)

| API | Chrome | Firefox | Safari |
|---|---|---|---|
| `showOpenFilePicker` / `showSaveFilePicker` | 86 | no | no |
| `StorageManager.getDirectory` (OPFS) | 86 | 111 | 15.2 |
| `Element.requestPointerLock` | 37 | 50 | 10.1 (not iOS) |

- `SharedArrayBuffer` needs a secure context and cross-origin isolation (COOP/COEP). [S]
  https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/SharedArrayBuffer
- Rust wasm threads need a nightly `-Z build-std` build. [U]

## 5. Build tooling

- Trunk 0.22.3 locates tools and downloads them when missing: wasm-bindgen from
  `github.com/rustwasm/wasm-bindgen/releases/download/{version}/...` and wasm-opt from
  `github.com/WebAssembly/binaryen/releases/...`. Built-in defaults: wasm-bindgen 0.2.128, wasm-opt
  `version_131`. It first looks for a system-installed tool, then its own cache; `--offline` fails on a
  mismatch. [V] https://raw.githubusercontent.com/trunk-rs/trunk/v0.22.3/src/tools.rs
- wasm-bindgen CLI version selection order: `Trunk.toml` tools setting, then the `wasm-bindgen` package in
  `Cargo.lock`, then `Cargo.toml`. [V]
  https://raw.githubusercontent.com/trunk-rs/trunk/v0.22.3/src/pipelines/rust/wasm_bindgen.rs
- wasm-bindgen 0.2.130 exists on crates.io and is not yanked; latest is 0.2.131 (2026-12-24). [V]
- web-sys 0.3.107, js-sys 0.3.107 and wasm-bindgen-futures 0.4.80 require `wasm-bindgen =0.2.130`; the
  newest releases (0.3.108, 0.4.81) require `=0.2.131`. [V] crates.io API `/crates/<name>/<version>/dependencies`
- The wasm-bindgen repository now lives at github.com/wasm-bindgen/wasm-bindgen (crates.io repository
  field). Whether Trunk's `rustwasm/...` download URL still redirects. [U] Avoided by pinning 0.2.130.
- wasm-bindgen-test 0.3.81, MIT OR Apache-2.0. The guide says "Run the tests with `wasm-pack test`". [V]
  https://raw.githubusercontent.com/wasm-bindgen/wasm-bindgen/main/guide/src/wasm-bindgen-test/usage.md
  That the runner binary ships only with the wasm-bindgen CLI package. [U] Either way it is not on this
  machine, so M0 does not use it.
- `trunkrs.dev` served an unrelated page to a subagent; use the GitHub repo and trunk-rs.github.io. [S]

## 6. File formats

### glTF 2.0

[V] https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html

- "glTF uses a right-handed coordinate system. glTF defines +Y as up, +Z as forward, and -X as right."
- "The units for all linear distances are meters." "All angles are in radians."
- Primitive modes: 0 POINTS, 1 LINES, ..., 4 TRIANGLES, 5 TRIANGLE_STRIP, 6 TRIANGLE_FAN. There is no quad
  or polygon mode.
- Winding: with a positive determinant of the node's global transform, triangle faces wind
  counter-clockwise.
- Material defaults: `baseColorFactor` [1,1,1,1], `metallicFactor` 1, `roughnessFactor` 1, `emissiveFactor`
  [0,0,0], `alphaMode` "OPAQUE", `alphaCutoff` 0.5, `doubleSided` false.
- When normals are absent, "client implementations MUST calculate flat normals".
- `COLOR_0`, `TEXCOORD_0` are standard semantics; application-specific attribute names must start with an
  underscore. `extras` is available on every object for application data.
- GLB: 12-byte header, little endian, JSON chunk type `0x4E4F534A`, BIN chunk type `0x004E4942`, chunks
  aligned to 4 bytes; media type `model/gltf-binary`. Accessor offsets must be multiples of the component
  size.
- Base colour textures are sRGB-encoded; factors are linear.

### n-gons in glTF

- `FB_ngon_encoding` is pull request #1620 on KhronosGroup/glTF; the extension directory does **not** exist
  on the `main` branch (HTTP 404), so it is not a merged, registered extension. [V]
  https://github.com/KhronosGroup/glTF/pull/1620 and
  https://raw.githubusercontent.com/KhronosGroup/glTF/main/extensions/2.0/Vendor/FB_ngon_encoding/README.md (404)
- Its exact encoding rule. [U] A review comment calls it a triangle-fan scheme suited to convex polygons.
- Any Khronos polygon or subdivision extension; how Blender's glTF add-on treats n-gons. [U]

### USD (prior art for the schema)

[V] https://openusd.org/release/api/class_usd_geom_mesh.html

- `UsdGeomMesh` stores `faceVertexCounts` and `faceVertexIndices`, has `subdivisionScheme` (Catmull-Clark by
  default), `creaseSharpnesses`, and `faceVarying` interpolation ("one element for each of the
  face-vertices"). SHARED.md copies the counts-plus-indices layout.

### Crates

| Crate | Version | Licence | Note | Tag |
|---|---|---|---|---|
| serde | 1.0.230 | MIT OR Apache-2.0 | | [V] |
| serde_json | 1.0.157 | MIT OR Apache-2.0 | | [V] |
| gltf / gltf-json | 1.4.1 (2024-05-10) | MIT OR Apache-2.0 | the repo's `examples/export` builds a `gltf_json::Root`, writes JSON with `to_writer_pretty` and GLB with `gltf::binary::Glb { .. }.to_writer` | [V] https://raw.githubusercontent.com/gltf-rs/gltf/main/examples/export/main.rs |
| base64 | 0.23.1 | MIT OR Apache-2.0 | | [V] |
| bytemuck | 1.25.2 | Zlib OR Apache-2.0 OR MIT | | [V] |
| stl_io | 0.11.1 | MIT | | [V] |
| zip | 9.10.1 | MIT | | [V] |
| rfd | 0.18.0, MSRV 1.92 | MIT | file dialogs; wasm behaviour [U] | [V] version/licence |
| tobj 4.0.5 (MIT), obj-rs 0.7.4, wavefront_obj 11.0.0 (MIT), ply-rs 0.1.3 (MIT), threemf 0.8.1 (0BSD) | | | | [S] |
| ron 0.12.3, rmp-serde 1.3.1, postcard 2.0.0-rc.5, bincode 3.0.0, ciborium 0.2.2 | | | not used | [S] |

- gltf-json has had no release since 2024-05. It is small and stable, but M0 writes GLB by hand anyway
  (about 150 lines with serde_json), so the track does not depend on it. [lead decision]
- wasm32 builds of any of these crates. [U] (all are pure Rust as far as known)

## 7. Prior art

Licences below are from the GitHub API unless stated. [S]

| Project | Licence | Lesson |
|---|---|---|
| SculptGL https://github.com/stephomi/sculptgl | MIT; archived | browser sculpting on triangles works; not a model for n-gons |
| Blockbench https://github.com/JannisX11/blockbench | GPL-3.0 | UX reference only |
| three.js https://github.com/mrdoob/three.js | MIT | editor is a reference for scene UI and glTF round trip |
| Graphite https://github.com/GraphiteEditor/Graphite | Apache-2.0 | Rust core in WASM with a web UI: the closest architectural relative |
| Truck https://github.com/ricosjp/truck | Apache-2.0 | Rust B-rep kernel; different domain |
| Fornjot, Bforartists, ArmorPaint | licence not parsed by the API | [U] |
| Dust3D, blackjack, Chili3D, Wings 3D, Rerun, makepad | not fetched | [U] |

## 8. Licence policy inputs

- cargo-deny 0.22.3 (MIT OR Apache-2.0): `cargo deny check licenses`. [V] version/licence; purpose [S]
  https://github.com/EmbarkStudios/cargo-deny
- cargo-about 0.9.3 (MIT OR Apache-2.0): generates a licence listing for all dependencies. [V]/[S]
  https://github.com/EmbarkStudios/cargo-about
- Khronos glTF-Validator: Apache License 2.0. [V]
  https://raw.githubusercontent.com/KhronosGroup/glTF-Validator/main/LICENSE
- Compatibility table (MIT, BSD, ISC, Zlib, BSL-1.0, Apache-2.0 fine; MPL-2.0 workable with care; LGPL risky
  when statically linked into one WASM file; GPL not usable). [U] General knowledge, not legal advice.
- Only direct dependencies were checked. The licences of the transitive tree (winit, web-sys features, font
  data, and so on) are unknown until `cargo deny` runs on a real lockfile. [U]

## 9. Testing tools

| Tool | Version | Licence | Tag |
|---|---|---|---|
| proptest | 1.12.0, MSRV 1.88 | MIT OR Apache-2.0 | [V] |
| criterion | 0.8.2 | Apache-2.0 OR MIT | [V] |
| image | 0.25.10 | MIT OR Apache-2.0 | [V] |
| egui_kittest | 0.38.1 | MIT OR Apache-2.0; README shows `harness.snapshot("name")` behind `wgpu` + `snapshot` features [S] | [V] version |
| cargo-fuzz 0.13.2, divan 0.1.21, quickcheck 1.1.0, image-compare 0.5.0 | | | [S] |

- Software GL/Vulkan in CI (SwiftShader, lavapipe), Playwright. [U]

## 10. Rust core on phones (option only)

- UniFFI 0.33.0 (2026-11-25), MPL-2.0; generates Kotlin and Swift bindings; "ready for production use" but
  pre-1.0; it generates bindings only and does not package the library. [V] version/licence (crates.io);
  [S] https://github.com/mozilla/uniffi-rs , https://mozilla.github.io/uniffi-rs/latest/
- Rust targets `aarch64-apple-ios`, `aarch64-apple-ios-sim`, `aarch64-linux-android`,
  `armv7-linux-androideabi`, `x86_64-linux-android` and `wasm32-unknown-unknown` are all in "Tier 2 without
  Host Tools". [V] https://raw.githubusercontent.com/rust-lang/rust/master/src/doc/rustc/src/platform-support.md
- Precedents with a shared Rust core on iOS and Android: Mozilla application-services (UniFFI), Matrix Rust
  SDK (Apache-2.0, `bindings/`), Bitwarden SDK (C bindings plus JSON wrapper), Signal libsignal (Java,
  Swift, TypeScript). [S] https://github.com/mozilla/application-services ,
  https://github.com/matrix-org/matrix-rust-sdk , https://github.com/bitwarden/sdk-sm ,
  https://github.com/signalapp/libsignal
- UniFFI copies large buffers across the boundary; iOS builds need a Mac with Xcode; binary size impact;
  cargo-ndk, swift-bridge and XCFramework details; WebGL2/WebGPU inside WKWebView. [U]

## 11. Consolidated list of unverified items that matter

1. manifold-rust builds and runs on wasm32-unknown-unknown inside our app (README claim only).
2. Every WASM size figure; the SPEC budget is a target.
3. Exact eframe feature set for a glow-only wasm build.
4. WebGL2 in headless Chrome on this machine (needed for the automated browser smoke test).
5. OpenSubdiv/Blender fractional crease behaviour; SHARED.md defines its own rule.
6. Transitive dependency licences.
7. Blender feature-usage evidence; the tiering is judgement.
8. egui touch, pen and IME quality on the web (matters from M5).
9. Firefox on Linux WebGPU status after 2026-10-02.
10. All phone-FFI costs (buffer copies, size, build machines).
11. BSL-1.0 and MPL-2.0 compatibility readings are not legal advice.
12. FB_ngon_encoding rule; it is not used.

## 12. Measured in M0 (2026-12-27)

- Size of the release build: 3 524 540 bytes of wasm, 1 117 737 with brotli (quality 11).
- Settles items 3, 4 and 6 of section 11: eframe builds with glow only, headless Chrome 158 gives a WebGL2
  context with SwiftShader, and all 90 packages in the build offer a permissive licence.
- Khronos glTF validator (npm `gltf-validator`): no errors, warnings or infos for the five GLB files that the
  browser test exports.
- eframe 0.38.1 leaves the canvas blank after a change of the pixel ratio: its handler sets the size of the
  canvas, which clears it, and does not draw. `web.rs` watches the canvas and draws again.
- The loader that trunk writes into the page breaks a content security policy without `'unsafe-inline'`.
  `pattern_script` in `Trunk.toml` replaces it with `start.js`.
