# pocketmesh-rust

3D mesh modeler (Blender-style): Rust compiled to WASM, in the browser. Part of [pocketcad](https://github.com/verdantbloom/pocketcad).

Status: milestone M0. It opens, edits and saves version 1 `.pmesh` files: select vertices, edges or faces, grab
them along an axis by pointer or by a typed distance, extrude and delete faces, move objects, undo and redo. It
applies the modifiers mirror, array, triangulate and subdivide, and exports GLB and STL. Modifiers cannot be added
or changed in the app yet; solidify and boolean are kept in the file, skipped and reported. [SPEC.md](SPEC.md)
says what comes next.

- [SPEC.md](SPEC.md): what gets built, milestone by milestone
- [RESEARCH.md](RESEARCH.md): sources, and what was not verified
- [Shared file format](https://github.com/verdantbloom/pocketcad/blob/main/MESH-FORMAT.md), which overrides this repo's SPEC.md where they differ
- [Shared test fixtures](https://github.com/verdantbloom/pocketcad/tree/main/fixtures/mesh)
- SHARED.md: this track's original format proposal, superseded

## Run

Needs [rustup](https://rustup.rs), which picks up the right Rust from `rust-toolchain.toml`, and
[trunk](https://trunkrs.dev) 0.22.3 or a later 0.22.

```sh
trunk serve --release        # then open http://127.0.0.1:8080/
```

Tab switches between Object Mode and Edit Mode. `1`, `2`, `3` choose vertices, edges or faces; `G` grabs and `E`
extrudes, then `X`, `Y`, `Z` lock to an axis, digits give a distance, Enter confirms and Esc cancels. Help in the
app lists the rest.

## Test

The tests read the shared fixtures from `../fixtures/mesh`, where they are in a checkout of the pocketcad
repository. Set `POCKETCAD_MESH_FIXTURES` to use another folder.

```sh
cargo test --workspace                          # everything but the browser, interface included
cargo test -p pmesh-core --test conformance -- --nocapture    # one line per fixture
cargo clippy --workspace --all-targets -- -D warnings

tools/release.sh
node tests/browser/run.mjs                      # dist/ in headless Chrome and Firefox
```

The browser test needs Node 22 or newer, Chrome, Firefox and geckodriver. It serves `dist/` from a subfolder under
a strict content security policy, runs every fixture in WebAssembly, opens each through the file picker, edits,
saves and exports, and fails on any message in Chrome's console. With `GLTF_VALIDATOR` set to the folder of the
npm package `gltf-validator` it also validates the GLB files. `?selftest=1` runs a short check in any browser.

After a change of dependencies, `node tools/licences.mjs` updates the notices and fails when a package is not
under a permissive licence.

## Build

```sh
trunk build --release
```

The result is in `dist/`. It is static and works from any folder of any web server. The
browser needs WebGL2. To publish a build, use `tools/release.sh`, which also keeps the folder names of your
machine out of it. The first build downloads wasm-bindgen and wasm-opt.

## Feedback

The Feedback button opens a form. Sending it posts to `/api/feedback` on the site the app came from, where
feedback-intake turns it into a **public** GitHub issue in this repo. It contains the words, the chosen chip,
a picture of the window unless that is unticked, the app version, renderer, number of objects and triangles,
the error messages on the screen, the window size, page path, time and browser type. File and document names
are kept out, as is everything the messages quote, and the document itself is not sent. The picture shows what
is on the screen, object names included. Nothing is sent before Send is pressed. If the service is there but
does not answer, the report waits in localStorage and goes later. On a host without the service the form says
that it could not send, and everything else works.

The form is in `feedback/`, an unchanged copy of the feedback-intake client; `feedback-setup.js` connects it.

## Layout

| Crate | Contents |
|---|---|
| `pmesh-core` | Documents, meshes, editing, modifiers, picking, undo, GLB and STL. Knows no browser |
| `pmesh-app` | The interface, on egui. Only its `web` module knows about the browser |

## Licence

0BSD. Third-party dependencies keep their own licences: see [THIRD-PARTY.md](THIRD-PARTY.md).
