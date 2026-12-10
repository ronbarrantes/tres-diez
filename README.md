# tres-diez

A lightweight 3D modeler for 3D printing: precise like CAD, easy to drive
from a laptop keyboard and trackpad, on Windows, Mac, Linux and in the
browser. ("Tres D" sounds like 3D.)

Right now it opens, measures and exports models. Modeling comes next: see
the [roadmap](docs/ROADMAP.md) and the [vision](docs/VISION.md).

## Download

| Windows | Mac (Apple Silicon) | Linux |
| --- | --- | --- |
| **[tres-diez-windows-x86_64.zip](https://github.com/ronbarrantes/tres-diez/releases/latest/download/tres-diez-windows-x86_64.zip)** | **[tres-diez-macos-arm64.app.zip](https://github.com/ronbarrantes/tres-diez/releases/latest/download/tres-diez-macos-arm64.app.zip)** | **[tres-diez-linux-x86_64.tar.gz](https://github.com/ronbarrantes/tres-diez/releases/latest/download/tres-diez-linux-x86_64.tar.gz)** |

These appear once the first version is merged into `main`. The app isn't
signed, so the first time:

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
the view is the printer's build space (Tina2 Plus to start with; change
it with `bed 100 120 100`).

### Open and export

- **Ctrl+O** (Cmd+O on a Mac) opens STL, 3MF or OBJ files, or drop them
  on the window. A file can hold several parts; each becomes an object.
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

- Click an object, or press **Tab** / **Shift+Tab**, to select it. The
  panel on the right shows its size, whether it's watertight (slicers
  need that), and its volume.
- **R** makes it a **reference**: see-through, measurable, never exported.
  Use one to build around something, like a drone to make a case for.
- **H** hides it, **B** puts it on the bed, **Delete** removes it,
  **Ctrl+Z** undoes.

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
| `size x 65` | scales evenly so it's 65 mm along X (or y, z) |
| `scale 25.4` | scales by a factor (inches to mm) |
| `fix 31.5` | scales so the last measurement is 31.5 mm |
| `move 10 0 0`, `move z 5` | moves by mm |
| `rotate x 90` | turns around an axis |
| `drop` | puts it on the bed, centred |
| `ref`, `hide`, `delete` | same as R, H, Delete |
| `select drone`, `rename case` | by name |
| `export 3mf` | exports straight away |
| `view top`, `frame`, `ortho` | views |
| `bed 100 120 100` | the printer's build size |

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
