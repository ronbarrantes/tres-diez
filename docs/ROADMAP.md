# Roadmap

What's being built now, what's planned, and what's done. Every PR updates
this file: tick off what it finishes, and drop or reword anything that's no
longer the plan. The big picture is in [VISION.md](VISION.md).

## Phase 1: import, view, export

1. [x] **Open and export** (v0.1). STL, 3MF and OBJ in and out; open with
   Ctrl+O or by dropping files; export with Ctrl+E. Units handled (3MF),
   Blender's Y-up OBJ turned Z up. Works natively and in the browser.
2. [x] **Look around** (v0.1). Trackpad: two fingers orbit, Shift pans,
   pinch zooms. Mouse: wheel zooms, drag orbits. Keys: arrows, 1 3 7 9 0
   views, 5 flat view, F frame. The printer's bed and build space with a
   10 mm grid.
3. [x] **Measure and fix scale** (v0.1). Click two points (corners snap);
   `fix 31.5` scales a model so the measurement matches a caliper; quick
   inches / cm / metres buttons.
4. [x] **References** (v0.1). Any object can be a see-through reference
   that's never exported.
5. [x] **Command line** (v0.1). `size x 65`, `move z 5`, `rotate x 90`,
   `drop`, `export 3mf` and more; Space to type, Up for history.
6. [ ] **Save and reopen a scene.** A project file, and the browser
   keeping the last scene between visits.
7. [ ] **Settings that stick:** printer, bed size, scroll mode.

## Phase 2: basic modeling (goal: the Air65 II keychain case)

- [ ] Boxes, rounded boxes, cylinders with exact sizes.
- [ ] Booleans: hollow out, cut openings, join (with a proven library).
- [ ] Move, turn and scale by dragging, with typed numbers during a drag.
- [ ] Printer profile with a clearance value.

## Phase 3: real CAD

- [ ] Sketch and extrude.
- [ ] Editable history: change any step, the model rebuilds.
- [ ] Gap and wall check for print-in-place parts.
- [ ] Ready-made hinge, keyring loop, snap-fit.

## Phase 4: sculpting

- [ ] Brushes, pen pressure, symmetry, for small figures.

## Phase 5: extras

- [ ] Gear generator and a check that gears turn without hitting.
- [ ] Online saving (maybe Convex).

## Not decided

- An icon (branding: ask Ron first).
