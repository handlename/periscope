# App icon

`periscope.icon` is the Icon Composer bundle (layered SVGs plus default/dark appearance settings). `packaging/bundle.sh` compiles it with `actool` into `Assets.car` (for macOS 26 Liquid Glass) and a fallback `periscope.icns` (for macOS 14–15).

`periscope.svg` and `periscope-dark.svg` are the standalone full-bleed vector sources, with `periscope-1024.png` and `periscope-dark-1024.png` rendered from them (`layers/` holds the individual layer SVGs).

For unbundled `cargo run` builds, the binary embeds `periscope-1024.png` and sets it as the Dock icon at launch (`crates/periscope/src/dock_icon.rs`); bundled `.app` builds use `Assets.car` / `periscope.icns` directly.
