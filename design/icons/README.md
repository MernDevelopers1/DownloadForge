# UI icons (Phase 13, P13-1)

24-unit stroke icons for the desktop toolbar, category tree, footer and empty state. The paths come from the canvas boards (`design/canvas/Desktop.dc.html`, `DesktopNarrow`, `EmptyMain`, `BrandIcons`); the few the boards do not draw (pause, delete-completed, start/stop queue, folder, file) use the same grid and stroke.

They are drawn in white: `desktop/build/icon_generator` turns each into a 48 px alpha mask in `assets/icons/`, and the app tints the masks from the theme tokens at run time, so they follow Dark and Light. Edit an SVG, then run `desktop/build/icon_generator .` from `downloadforge/` (ctest `icons_generated` fails until you do).
