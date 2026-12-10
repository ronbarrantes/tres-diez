# tres-diez

A lightweight 3D modeler for 3D printing, in Rust (eframe/egui UI, OpenGL /
WebGL 2 through glow, glam maths). The plan is in
[docs/VISION.md](docs/VISION.md). Mainly used on an M3 MacBook Pro and in
a basic browser, with a laptop keyboard and trackpad; maybe a 2012
MacBook Air running Arch.

## How to work here

Same as [daw](https://github.com/ronbarrantes/daw): follow
[docs/WORKFLOW.md](docs/WORKFLOW.md). In short: questions aren't
requests. Answer, offer to build, and wait for a clear "yes, build it".
Then turn each request into as few PRs as makes sense, bump the version in
each, and merge to `main` once CI is green; the Build workflow tags and
publishes the release. Only ask Ron first for big breaking changes, and
for anything about naming or branding (the name, file extension, icon).

Keep [docs/ROADMAP.md](docs/ROADMAP.md) and the guides (README, F1 help)
up to date in every PR.

Ron reads in short bursts: keep replies short and plain.

## Code

- Units are millimetres, Z is up, everywhere inside the app. Each file
  format converts on the way in and out (`src/formats/`: STL, OBJ with Y
  up like Blender, 3MF with its units).
- `src/poly.rs`: the editable model, faces with any number of sides
  (polygon modeling like Maya / Blender); it's triangulated into
  `src/mesh.rs`, the triangle mesh for drawing, picking and export
  (welding, bounds, watertight check, volume, ray hits).
  `src/shapes.rs`: starting shapes. `src/boolean.rs`: join, subtract,
  overlap and split (BSP trees, then tidied back to a watertight model).
  `src/edit.rs`: edit mode's tools
  (extrude, inset, loop cut...) on the poly model, each tested on its
  own; `src/edit_mode.rs`: edit mode in the app (selection, keys). `src/scene.rs`: objects (each keeps
  both), selection, undo.
- `src/transform.rs`: move / rotate / scale (W E R) with the pointer, axis
  locks and typed numbers; the 3D view draws it live with a model matrix
  and it's baked into the mesh when applied.
- `src/camera.rs`: the orbit camera and its matrices.
  `src/render.rs`: the OpenGL drawing (flat shading from screen-space
  derivatives, lines for the grid and measurements).
  `src/viewport.rs`: the 3D view's input, picking, measuring and labels.
- `src/project.rs`: saved scenes, a 3MF with tres-diez's data inside
  (`Metadata/tres-diez.json`), also kept by the browser.
- `src/app.rs`: the app shell, panels, keys and running commands;
  `src/commands.rs`: parsing the command line; `src/help.rs`: the F1
  guide (keep it in step with the README).
- The web version is the same app built for `wasm32-unknown-unknown`:
  `src/web.rs` has the browser-only parts (uploads, downloads), `web/`
  the page and build script. Keep both builds working; no threads or
  file paths on the web.
- Before pushing: `cargo fmt`, `cargo clippy --all-targets` with no
  warnings, `cargo test`, and `cargo clippy --target wasm32-unknown-unknown`.
- Controls: keyboard and trackpad first. Everything has a key or a
  command, and the keys that apply right now are shown along the bottom.
  Everything also works with a mouse or pen alone. No numpad needed.
- Stick to glyphs egui's default font has; arrows like → and ▼ don't
  render.
