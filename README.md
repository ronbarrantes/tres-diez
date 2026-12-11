# tres-diez

A lightweight 3D modeler for 3D printing: precise like CAD, easy to drive
from a laptop keyboard and trackpad, on Windows, Mac, Linux and in the
browser. ("Tres D" sounds like 3D.)

Right now it has starting shapes, move / rotate / scale with exact
numbers, an edit mode like Blender's (extrude, inset, bevel, loop cut,
knife, merge, fill, bridge, smooth, walls), symmetry, duplicates and
arrays, joining and cutting solids, cutting in two, measuring, saving
scenes, and STL / 3MF / OBJ in and out. Print checks come next: see the
[roadmap](docs/ROADMAP.md) and the [vision](docs/VISION.md).

## Download

| Windows | Mac (Apple Silicon) | Linux |
| --- | --- | --- |
| **[tres-diez-windows-x86_64.zip](https://github.com/ronbarrantes/tres-diez/releases/latest/download/tres-diez-windows-x86_64.zip)** | **[tres-diez-macos-arm64.app.zip](https://github.com/ronbarrantes/tres-diez/releases/latest/download/tres-diez-macos-arm64.app.zip)** | **[tres-diez-linux-x86_64.tar.gz](https://github.com/ronbarrantes/tres-diez/releases/latest/download/tres-diez-linux-x86_64.tar.gz)** |

The app isn't signed, so the first time:

- **Windows:** "Windows protected your PC": **More info**, then **Run
  anyway**.
- **Mac:** open it, click **Done**, then **System Settings → Privacy &
  Security → Open Anyway**. Or in Terminal:
  `xattr -dr com.apple.quarantine tres-diez.app`
- **Linux:** `tar xzf tres-diez-linux-x86_64.tar.gz && ./tres-diez/tres-diez`

**Web version:** once GitHub Pages serves the `web-build` branch, it's at
<https://ronbarrantes.github.io/tres-diez/>.

## Use

Sizes are in millimetres and Z is up, like on a 3D printer. The box in
the view is the **canvas**. Set it to your printer's build size to see
what fits: click **Canvas** at the top right, or type
`canvas 100 120 100`.

### Shapes

- **Shift+A** (or **Add** at the top) adds a box, cylinder, sphere, cone,
  plane or torus; press 1 to 6 or click one. It lands in the middle of
  the floor.
- For exact sizes, type it: `box 40 20 5` (width depth height),
  `cylinder 10 20` (diameter height), `sphere 20`, `cone 20 30`,
  `plane 40 40`, `torus 30 8` (outer and tube diameters). Round shapes
  take a number of sides at the end, e.g. `cylinder 10 20 96`.

### Move, rotate, scale

Like Maya: **W** moves, **E** rotates, **R** scales the selected object
(or use the buttons on the left). The other tools sit on the shelf
along the top: shapes, duplicate, mirror and join / subtract for objects;
extrude, bevel and the rest while editing. **Edit** on the left switches
editing on and off (Tab does too).

- **The buttons give handles** on the selection (an object, or points,
  edges and faces in edit mode): drag an arrow to move along it, a ring
  to turn around that axis, a cube to stretch along it. The square in the
  middle moves freely or scales evenly; with Move, dragging the object
  itself moves it too. Clicks still select, and dragging empty space
  turns the view. **Q** or **Esc** puts the handles away.
- **The keys follow the pointer** from where it is. Moves slide along
  the floor, so things keep their height. A drag carries it instead of
  turning the view.
- **X**, **Y** or **Z** locks it to an axis; press it again to free it.
  Or hold **Shift**: it keeps to the direction it's moving most.
- Type a number for an exact amount: `W`, `X`, `30`, **Enter** moves 30 mm
  along X. Rotate takes degrees (around Z unless you pick an axis), scale
  a factor.
- Hold **Ctrl** to snap: whole mm, 15° steps, tenths.
- **Enter** or a click applies, **Esc** or a right-click cancels.

### Edit mode: points, edges, faces

**Tab** edits the selected object (or click **Edit**); Tab again
finishes. It works like Blender's.

- **1**, **2**, **3** pick what clicks select: points, edges or faces.
  **Shift+click** adds or removes, **A** selects all or nothing, **B**
  then a drag selects everything in a box. **Double-click** (or
  **Alt+click**) an edge selects its whole loop, or a face the ring of
  faces around; **]** and **[** grow and shrink the selection.
- **W**, **E**, **R** move, rotate and scale the selection, with axis
  locks and typed numbers as above.
- The tools, also on the left and in the **Edit** menu. Each takes a
  typed number, or a command like `extrude 5`:

| Key | Tool | Does |
| --- | --- | --- |
| Shift+E | extrude | pulls faces out (or edges into new faces); type how far |
| Shift+I | inset | shrinks faces into themselves, with a ring around |
| Ctrl+B | bevel | rounds or chamfers the selected edges; drag or type the width, Up / Down for more steps round |
| L | loop cut | cuts all the way round across the selected edge; `cut 3` makes 3 |
| K | knife | cuts a face between two points, or through two edges' middles |
| Shift+M | merge | merges points into one |
| Shift+F | fill | fills holes, or makes a face through 3 or more points |
| Shift+B | bridge | joins two faces with a tube: inset top and bottom, then bridge, for a hole through |
| Shift+S | smooth | rounds the whole object off (`subdivide` keeps the shape) |
| X | delete | deletes the selection |

- `bevel 1 4` bevels the selected edges 1 mm, rounded in 4 steps; outside
  edit mode `bevel 1` does every sharp edge, and `round 1` rounds them
  smoothly. Corners where bevelled edges meet get a cap.
- **Walls** (`shell 1.6`): hollows it into 1.6 mm walls, like a case.
  The selected faces become the opening; with none selected (or outside
  edit mode) it's a closed hollow part.
- **Exact positions**: the panel on the right shows where the selection
  (or the object) is; drag or click a number to type. `at z 0` puts the
  selected points flat at height 0, `at 10 0 5` puts their middle there.
  While moving with **W**, hold **V** to snap onto the nearest corner
  of other geometry.
- `weld 0.01` merges points closer than 0.01 mm, `relax` evens out the
  selected points, `flip` turns faces inside out. `fill`, `smooth`,
  `subdivide`, `weld` and `flip` also work on a whole object outside edit
  mode, e.g. to close holes in a downloaded model.
- In edit mode, 1 2 3 are taken, so change the view with **7**, **9**,
  **0** or `view front`.
- The status line warns if a change leaves the object not watertight.

### Copies, mirrors and symmetry

- **Shift+D** duplicates the selected object (or, in edit mode, the
  selected faces) and starts moving the copy; **Esc** takes it back.
- **Symmetry** (**Shift+X**, `symmetry x`, or the panel on the right): the
  object is cut down its middle and you edit the + side; the other side
  follows, joined in the middle. Good for faces, cars, anything
  symmetric. `symmetry off` makes both halves real.
- `mirror x` (or the Mirror buttons) flips the object, or the selection,
  across its middle.
- **Array**: copies in a row. `array 12 x 15 scale 0.95 turn 5` makes 12
  in all, 15 mm apart along X, each 5% smaller and turned 5° more than
  the one before; e.g. the segments of an articulated dragon. The panel
  on the right has the same settings.

### Join, subtract, split

Like Tinkercad or Blender's booleans, for solid (watertight) parts:

- `join Cylinder` makes the selected object and Cylinder one part.
- `subtract Cylinder` cuts Cylinder out of the selected object: holes,
  pockets, a slot for a keyring.
- `overlap Cylinder` keeps only where they overlap.
- `split z 5` cuts the selected object in two at z 5 (no number: through
  its middle), both halves closed: e.g. a case and its lid.

The other object is used up (**Ctrl+Z** brings it back; **Shift+D** first
to keep a copy). The panel on the right has the same, under **Combine and
split**. Where shapes only just touch at odd angles the result can,
rarely, come out with a crack a few microns wide: the panel then says
it's not watertight, and `fill` closes it.

### Save, open and export

- **Ctrl+S** saves the scene as a **3MF** file (**Ctrl+Shift+S**: save
  as). Slicers open it like any 3MF; tres-diez reopens it with
  everything editable: faces, names, references, symmetry, the canvas.
  In the browser it goes to your downloads.
- The **browser** version also keeps your scene between visits by
  itself. `new` (or **File > New scene**) starts over; Ctrl+Z brings the
  old one back. The desktop version asks before closing with unsaved
  changes; the name at the top gets a * when there are some.
- **Ctrl+O** (Cmd+O on a Mac) opens a saved scene, or STL, 3MF or OBJ
  files, or drop them on the window. A file can hold several parts; each
  becomes an object.
- **Ctrl+E** exports every visible object that isn't a reference:
  - **STL** for any slicer;
  - **3MF** for slicers too, keeping parts separate;
  - **OBJ** for Blender, ZBrush and others. Blender's OBJ files are Y up,
    so they're turned Z up on the way in and back on the way out.
- Files without units can arrive in the wrong size. The status line says
  how big it is; the **inches / cm / metres to mm** buttons fix it.

### Look around

| Trackpad | Mouse | Keys |
| --- | --- | --- |
| Two fingers: orbit | Drag: orbit | Arrows: orbit |
| Shift + two fingers: pan | Right or middle drag: pan | Shift+Arrows: pan |
| Pinch: zoom | Wheel: zoom | = and -: zoom |

- **1**, **3**, **7**: front, right and top view; **9** flips to the other
  side; **0** goes home. **5** switches between flat (ortho) and
  perspective. **F** fits the selected object, or everything.
- If scrolling does the wrong thing, pick **View → Scrolling**: always
  orbit (trackpad) or always zoom (mouse wheel).

### Objects

- Click an object, or press **]** / **[**, to select it. The
  panel on the right shows its size, whether it's watertight (slicers
  need that), and its volume.
- **Shift+R** makes it a **reference**: see-through, measurable, never
  exported. Use one to build around something, like a drone to make a
  case for.
- **H** hides it, **B** puts it on the floor in the middle, **Delete**
  removes it, **Ctrl+Z** undoes.

### Units

Millimetres to start with. Pick **mm**, **cm** or **in** from the View
menu, from the canvas size at the top right, or type `units in`. Sizes,
positions, measurements, the canvas and typed numbers then use that
unit, and the grid becomes 1 inch with inches. Say a unit to use
another one once: `move x 5mm`, `size z 2cm`, `box 1in 2in 0.5in`.
Exported files are always millimetres, which is what slicers expect.
The browser remembers your choice, and a saved scene keeps its units.

### Measure

- **M**, then click two points. Clicks near a corner snap to it. The
  distance shows on the view and below it, with how far along X, Y and Z.
- To match a downloaded model to the real thing: measure something on
  it, then type `fix` and what your caliper reads, e.g. `fix 31.5`. The
  whole model scales so the measurement matches.

### Command line

Press **Space** (or **/**), type, **Enter**. **Up** brings back earlier
commands. **F1** lists them all.

| Command | Does |
| --- | --- |
| `box 40 20 5`, `cylinder 10 20`... | adds a shape |
| `size x 65` | scales evenly so it's 65 mm along X (or y, z) |
| `scale 25.4` | scales by a factor (inches to mm) |
| `fix 31.5` | scales so the last measurement is 31.5 mm |
| `move 10 0 0`, `move z 5` | moves by mm |
| `rotate x 90` | turns around an axis |
| `drop` | puts it on the floor, in the middle |
| `ref`, `hide`, `delete` | same as R, H, Delete |
| `select drone`, `rename case` | by name |
| `export 3mf` | exports straight away |
| `save`, `saveas`, `new` | the scene file |
| `view top`, `frame`, `ortho` | views |
| `canvas 100 120 100` | the canvas size, e.g. your printer's |
| `edit`, `extrude 5`, `inset 2`, `cut 2`... | edit mode and its tools (above) |
| `bevel 1 4`, `round 1` | rounded or chamfered edges (above) |
| `join`, `subtract`, `overlap`, `split z 5` | combine solids, cut in two (above) |
| `shell 1.6`, `at z 0`, `loop`, `grow`, `shrink` | walls, exact positions, selecting (above) |
| `duplicate`, `mirror x`, `symmetry x`, `array 10 x 12` | copies and mirrors (above) |

## Build it yourself

Install [Rust](https://rustup.rs), then:

```sh
cargo run --release
```

On Linux the file dialogs need a desktop portal (any desktop has one).

The web version:

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version <the wasm-bindgen version in Cargo.lock>
./web/build.sh
```

Then serve `web/dist` (e.g. `python3 -m http.server -d web/dist`).

How the work flows from idea to release: [docs/WORKFLOW.md](docs/WORKFLOW.md).
