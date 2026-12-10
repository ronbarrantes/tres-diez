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
            ("Ctrl+E", "export"),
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
        "Objects",
        &[
            ("Tab / Shift+Tab", "select the next / previous object"),
            ("Esc", "deselect, or stop measuring"),
            ("M", "measure: click two points"),
            ("R", "make it a reference, or a part again"),
            ("H", "hide or show"),
            ("B", "put it on the bed"),
            ("Delete", "remove"),
            ("Ctrl+Z / Ctrl+Shift+Z", "undo / redo"),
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
printer's build space.

A reference is a model you build around, like a drone to make a case \
for. It shows see-through, can be measured, and is never exported.

To check a downloaded model against the real thing: measure something \
on it (M, then two clicks), then type fix and the size your caliper \
reads, e.g. fix 31.5. The whole model scales to match.

Blender's OBJ files are Y up; tres-diez turns them Z up on the way in \
and back on the way out.";
