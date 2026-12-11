//! The F1 guide. Keep it in step with the README's "Use" section.

/// Keys, grouped. Every key is a shortcut for something on screen or in
/// the command line.
pub const KEYS: &[(&str, &[(&str, &str)])] = &[
    (
        "Files",
        &[
            (
                "Ctrl+O",
                "open STL, 3MF or OBJ (or drop files on the window)",
            ),
            (
                "Ctrl+S",
                "save the scene (a 3MF file that reopens as it was)",
            ),
            ("Ctrl+Shift+S", "save as (on the desktop)"),
            ("Ctrl+E", "export"),
        ],
    ),
    (
        "Units",
        &[
            ("units mm / cm / in", "show and type lengths in that unit"),
            (
                "5mm, 2cm, 1in",
                "say a unit to use it once, e.g. move x 1in",
            ),
            (
                "View menu",
                "or pick the units there, or on the canvas size",
            ),
        ],
    ),
    (
        "Look around",
        &[
            ("Arrows", "orbit"),
            ("Shift+Arrows", "pan"),
            ("= / -", "zoom in / out"),
            ("1 / 3 / 7", "front / right / top view"),
            ("9", "the other side: back, left or bottom"),
            ("0", "home view"),
            ("5", "flat (ortho) or perspective"),
            ("F", "frame: fit the selected object, or everything"),
        ],
    ),
    (
        "Trackpad",
        &[
            ("Two fingers", "orbit"),
            ("Shift + two fingers", "pan"),
            ("Pinch", "zoom"),
            ("Click", "select"),
            ("Click-drag", "orbit (Shift: pan)"),
        ],
    ),
    (
        "Mouse",
        &[
            ("Wheel", "zoom"),
            ("Left drag", "orbit (Shift: pan)"),
            ("Right or middle drag", "pan"),
        ],
    ),
    (
        "Shapes",
        &[
            (
                "Shift+A",
                "add a shape: box, cylinder, sphere, cone, plane, torus",
            ),
            ("1 - 6", "in the Add window: pick one"),
        ],
    ),
    (
        "Move, rotate, scale",
        &[
            ("W / E / R", "move / rotate / scale the selected object"),
            (
                "Move / Rotate / Scale buttons",
                "handles: drag an arrow, ring or cube (the square: freely)",
            ),
            ("Pointer", "it follows; moves slide along the floor"),
            (
                "Drag",
                "carry it, let go to apply (the buttons work this way)",
            ),
            ("X / Y / Z", "lock to an axis (again to free it)"),
            ("Shift", "hold to keep to the direction it moves most"),
            ("12.5", "type an exact amount: mm, degrees or a factor"),
            ("Ctrl", "hold to snap: 1 mm, 15°, 0.1"),
            ("Enter, click or let go", "apply"),
            ("Esc or right-click", "cancel"),
        ],
    ),
    (
        "Objects",
        &[
            ("] / [", "select the next / previous object"),
            ("Q", "back to selecting"),
            ("Esc", "deselect, or stop measuring"),
            ("M", "measure: click two points"),
            (
                "Hold V (while moving)",
                "snap onto a corner of another object",
            ),
            ("Shift+R", "make it a reference, or a part again"),
            ("H", "hide or show"),
            ("B", "put it on the floor, in the middle"),
            ("Shift+D", "duplicate, then move the copy"),
            ("Shift+X", "symmetry across X on or off"),
            ("Delete", "remove"),
            ("Ctrl+Z / Ctrl+Shift+Z", "undo / redo"),
        ],
    ),
    (
        "Edit mode (points, edges, faces)",
        &[
            ("Tab", "edit the selected object, or finish"),
            ("1 / 2 / 3", "pick points / edges / faces"),
            ("Click, Shift+click", "select, add or remove"),
            ("A", "select all, or nothing"),
            ("B, then drag", "box select (Shift adds)"),
            (
                "Double-click or Alt+click",
                "select a whole edge loop or face ring",
            ),
            ("] / [", "grow / shrink the selection"),
            ("W / E / R", "move / rotate / scale the selection"),
            ("Shift+E", "extrude: pull faces or edges out"),
            ("Shift+I", "inset: shrink faces into themselves"),
            ("Ctrl+B", "bevel the selected edges; Up / Down to round"),
            ("L", "loop cut across the selected edge"),
            ("K", "knife: cut between two points or edges"),
            ("Shift+M", "merge points into one"),
            ("Shift+F", "fill a hole, or make a face"),
            ("Shift+B", "bridge two faces: a hole through"),
            ("Shift+S", "smooth: round it off"),
            ("Shift+D", "duplicate the selected faces, then move them"),
            ("Shift+X", "symmetry: edit one half, the other follows"),
            ("X or Delete", "delete the selection"),
            ("Esc", "select nothing; again to finish"),
        ],
    ),
    (
        "Command line",
        &[
            ("Space or /", "type a command"),
            ("Enter", "run it"),
            ("Up / Down", "earlier commands"),
            ("Esc", "leave the command line"),
        ],
    ),
];

pub const ABOUT: &str = "\
Sizes are in millimetres, Z is up, like on a 3D printer. The box is the \
canvas: set it to your printer's build size (canvas 100 120 100, or the \
Canvas menu at the top right) to see what fits.

Saving (Ctrl+S) writes a 3MF file. Slicers open it like any 3MF; \
tres-diez reopens it with everything editable: faces, names, references, \
symmetry and the canvas. The browser version also keeps your scene \
between visits by itself. new starts an empty scene.

A reference is a model you build around, like a drone to make a case \
for. It shows see-through, can be measured, and is never exported.

To check a downloaded model against the real thing: measure something \
on it (M, then two clicks), then type fix and the size your caliper \
reads, e.g. fix 31.5. The whole model scales to match.

Edit mode works like Blender's: Tab in, pick points, edges or faces, \
and change the shape. In edit mode 1 2 3 pick what to select, so use 7, \
9 and 0 (or view front) to change the view. Every tool takes a typed \
number too: Shift+E then 5 and Enter pulls faces out exactly 5 mm.

Symmetry (Shift+X, or symmetry x): the object is cut down its middle and \
you edit the + side; the other side follows, joined in the middle. \
symmetry off makes both halves real again. mirror x just flips it.

Copies in a row, e.g. the segments of an articulated dragon: array 12 \
x 15 scale 0.95 makes 12 copies 15 mm apart along X, each 5% smaller \
than the one before (also in the panel on the right).

Exact positions: type them in the panel on the right (drag or click a \
number), or use at: at z 0 puts the selected points (or the object's \
bottom) at height 0; at 10 0 5 puts their middle there. While moving \
with W, hold V to snap onto the nearest corner of other geometry.

Rounded or chamfered edges: select edges (2, then click; double-click \
for a whole loop), Ctrl+B, move the pointer right or type the width, \
Up / Down for a rounder or flatter bevel, Enter. Or type bevel 1 4: 1 mm, \
rounded in 4 steps. Outside edit mode, bevel 1 does every sharp edge of \
the object, and round 1 rounds them smoothly.

Holes and joins: put a shape where the hole goes, select the part, \
then subtract Cylinder (or Combine and split in the panel). join \
Cylinder makes them one part, overlap keeps only the shared bit. The \
other shape is used up: Shift+D it first to keep a copy. split z 5 cuts \
the part in two at z 5, both halves closed, e.g. a case and its lid.

A case or box with walls: shell 1.6 (or the Walls button) hollows the \
object into 1.6 mm walls. In edit mode, the selected faces become the \
opening, e.g. select the top face for an open box.

A hole through a part: select the top and bottom faces (Shift+click; 9 \
shows the other side), inset them (Shift+I), then bridge (Shift+B).

Blender's OBJ files are Y up; tres-diez turns them Z up on the way in \
and back on the way out.";
