# App icon

`periscope.svg` is the source of the app icon, drawn for this project. `periscope-1024.png` is rendered from it, because the release runner has no SVG renderer:

```sh
rsvg-convert -w 1024 -h 1024 packaging/icon/periscope.svg -o packaging/icon/periscope-1024.png
```

`packaging/bundle.sh` scales the PNG into an iconset with `sips` and turns it into `periscope.icns` with `iconutil`.

The binary also embeds `periscope-1024.png` and sets it as the Dock icon at launch (`crates/periscope/src/dock_icon.rs`). Without that, the Dock can keep showing an icon it cached for the bundle identifier before the bundle had one, and `cargo run` builds, which have no bundle, show a generic icon.
