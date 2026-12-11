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
   views, 5 flat view, F frame. A 10 mm grid on the floor.
3. [x] **Measure and fix scale** (v0.1). Click two points (corners snap);
   `fix 31.5` scales a model so the measurement matches a caliper; quick
   inches / cm / metres buttons.
4. [x] **References** (v0.1). Any object can be a see-through reference
   that's never exported.
5. [x] **Command line** (v0.1). `size x 65`, `move z 5`, `rotate x 90`,
   `drop`, `export 3mf` and more; Space to type, Up for history.

## Phase 2: shapes and shaping (goal: the Air65 II keychain case)

Polygon modeling like Maya or Blender, with typed numbers everywhere for
precision.

1. [x] **Canvas, shapes, move / rotate / scale** (v0.2). A canvas you
   size yourself instead of a printer; box, cylinder, sphere, cone, plane
   and torus with exact sizes (Shift+A or `box 40 20 5`); W / E / R to
   move, rotate and scale with the pointer, X / Y / Z axis locks, typed
   amounts and Ctrl snapping. Since v0.8.1 the buttons wait for a drag
   (no jump), and a drag carries the object instead of turning the view. Since v0.8.3 the left bar is short (select, move, rotate,
   scale, measure, add, an Edit switch, points / edges / faces) and the
   tools sit on a shelf along the top that spills onto more rows. Shift
   keeps a move to one direction; holding V snaps onto corners.
2. [x] **Edit mode** (v0.3). Tab in; select points, edges or faces
   (click, Shift+click, A, B box select); move them with W / E / R;
   extrude, inset, loop cut, knife, merge, weld, fill holes and make
   faces, bridge two faces (holes through), smooth and subdivide, relax,
   flip. Every tool takes a typed number.
3. [x] **Mirror and duplicate** (v0.4).
   - Symmetry in edit mode: model one half and the other side follows,
     joined down the middle (for a face, a car, a segment).
   - Mirror an object across X, Y or Z.
   - Duplicate (Shift+D), and an array: many copies in a row, each moved,
     turned or shrunk a little (e.g. the segments of an articulated
     dragon).
4. [x] **Precision and selecting** (v0.6).
   - Walls: `shell 1.6` hollows a part into walls; selected faces become
     the opening (a case, a box).
   - Exact positions in the side panel and with `at z 0`; holding V snaps
     onto other geometry's corners while moving.
   - Loop select (double-click or Alt+click), grow and shrink (] [).
5. [x] **Bevel** (v0.7). Round or chamfer edges (Ctrl+B or `bevel 1 4`):
   a typed width and number of steps round, corners capped; outside
   edit mode, every sharp edge at once.
6. [x] **Booleans** (v0.8). `join`, `subtract` and `overlap` two solids;
   `split z 5` cuts one in two with both halves closed. Hollowing is
   `shell` (v0.6).
7. [x] **Save and reopen a scene** (v0.5). Ctrl+S saves a 3MF that
   slicers open and tres-diez reopens fully editable; the browser keeps
   the last scene; the desktop asks before closing unsaved work.
8. [ ] Settings that stick: canvas size, scroll mode.
9. [x] **Units** (v0.9). Show and type lengths in mm, cm or inches
   (`units in`, the View menu or the canvas size); a unit after a number
   works anywhere (`move x 5mm`). The grid is 1 inch with inches. Files
   stay in mm. Also in v0.9: the shelf along the top, one Edit switch,
   Shift keeps a move to one direction and V snaps onto corners.
10. [x] **Handles** (v0.10). The Move, Rotate and Scale buttons put
   handles on the selection: arrows, rings and cubes per axis and a square
   in the middle, the same size on screen at any zoom. In edit mode too.

## Phase 3: built for printing

- [ ] Clearance setting, and a gap and wall check for print-in-place parts.
- [ ] Overhang check: faces steeper than about 45° shown, so supports
  can be avoided.
- [ ] Ready-made hinge, keyring loop, snap-fit, and a print-in-place
  joint for articulated prints.

## Phase 4: sculpting

- [ ] Brushes, pen pressure, symmetry, for small figures.

## Phase 5: extras

- [ ] Gear generator and a check that gears turn without hitting.
- [ ] Online saving (maybe Convex).

## Not decided

- An icon (branding: ask Ron first).
