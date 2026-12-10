# tres-diez: vision

*"Tres D" sounds like 3D.*

A lightweight 3D modeler for making things on a 3D printer: precise like CAD,
with easy controls, and sculpting later for small figures. It runs on
Windows, Mac, Linux and in the browser, like
[daw](https://github.com/ronbarrantes/daw).

## Why

Blender can do almost anything, but its controls are hard to learn. Maya,
ZBrush and AutoCAD were fun, but they're big and expensive. tres-diez does
the part that's needed for printing, and keeps it simple.

## Who it's for and what gets made

- **Mostly mechanical parts:** flat faces, holes, cases, brackets,
  **hinges** (including print-in-place ones, like a wet floor sign with
  a working hinge inside).
- **Sometimes a small figure**, like a tabletop miniature.
- **Size:** up to about 10 × 10 × 10 cm.
- **Printer now:** Tina2 Plus V3 (about 100 × 120 × 100 mm bed, 0.4 mm
  nozzle). Others may come later, so the printer is a profile, not
  built in.
- **First real project:** a keychain case for a BetaFPV Air65 II drone.

## Top priorities

1. **Model, then print:** exact sizes in mm, and the result prints the
   way it was drawn.
2. **Model, then export to other programs:** Blender, ZBrush and others.
3. **First thing to work: import and export.**

## What it does

### Precise modeling (first)

- **Polygon modeling, like Maya or Blender:** start from shapes (box,
  cylinder, sphere...) and shape the mesh directly: select vertices,
  edges or faces, extrude, cut, merge, bevel, smooth.
- **CAD precision from typed numbers:** every shape, move, turn, extrude
  and bevel takes an exact amount in mm or degrees, plus snapping and
  measuring.
- (Decided v0.2: this instead of a CAD-style editable "recipe" of steps.
  Changing an early step means editing the mesh, not re-running history.)
- Booleans (join, cut, hollow) with a proven library, later.

### Built for printing

- **Canvas:** the space you work in, sized to your printer's build size
  if you like. No printer is built in.
- **Clearance** value (e.g. 0.3 mm), dialed in once with a test print.
  Fits use it automatically.
- **Gap and wall check:** highlights gaps too small to stay separate
  (print-in-place parts would fuse) and walls too thin to print.
- **Overhang check:** shows faces steep enough to need supports, so a
  design can avoid them (the slicer still makes the supports).
- **Ready-made parts** (later): hinge, snap-fit, keyring loop, screw boss,
  with clearance built in.

### Reference models

- **Import** STL, OBJ or 3MF as a reference: visible, see-through, never
  exported.
- **Measure** it and compare against a digital caliper.
- **Fix scale** by typing the real size of one measured thing.
- Build around it, e.g. a case around a drone.

### Sculpting (later)

- A separate mode, like Blender's. A precise part can become a sculpt
  mesh; it doesn't go back.
- Sized for small figures at FDM detail, not millions of polygons.
- Pen pressure with a Wacom tablet.

### Extras (maybe)

- A gear generator and a check that gears mesh and turn without hitting
  (not full physics).
- **Online saving**, probably with Convex.

## Controls

- **Keyboard and trackpad first.** That's the main setup, especially in
  the browser on a laptop.
- **A command line** like AutoCAD: type `box 40 20 5`, `hole 3`,
  `move x 10`. Numbers can be typed during any drag.
- **Keys are shown, not hidden:** on-screen hints say what can come next.
  No numpad needed.
- **Trackpad:** two fingers orbit, pinch zooms, Shift + two fingers pans.
- **Mouse and Wacom pen** work fully too.

## Formats

To be chosen, but likely:

- **To printers:** STL, 3MF.
- **To other programs:** OBJ (Blender, ZBrush), maybe glTF.
- **Import:** the same.
- **STEP** (for other CAD programs) isn't possible with a mesh-based
  approach; maybe much later.

## Not in scope

- Animation, rigging, film-style rendering (subsurface scattering and so
  on). Simple, clear shading only.

## Where it runs

- Windows, Mac, Linux and the web, from one codebase.
- Mainly the M3 MacBook Pro and a basic web browser; maybe the 2012 Air
  (precise modeling should be fine there, heavy sculpting won't).

## Phases (rough)

1. **Import, view, export.** Open STL / OBJ / 3MF, look around with
   trackpad and keys, measure, export.
2. **Basic modeling.** Primitives with exact sizes, booleans (hollow,
   cut), move / rotate / scale by typed numbers, printer bed and profile.
   Goal: the Air65 II keychain case.
3. **Real CAD.** Sketch and extrude, editable history, gap and wall
   check, ready-made hinge and loop.
4. **Sculpting.** Brushes, pen pressure, symmetry.
5. **Extras.** Gears, online saving.

## How it's built

- Same stack and way of working as daw: Rust, egui, OpenGL / WebGL 2,
  the same workflow, CI and releases.
- Phase 1 (import, view, measure, export) is the first build; see
  [ROADMAP.md](ROADMAP.md) for where things stand.
