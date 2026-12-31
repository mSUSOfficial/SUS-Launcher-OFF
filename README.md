# SUS Launcher

SUS Launcher is a Windows-focused Minecraft Java launcher built with Tauri 2, Rust, React and TypeScript.

## Current development status

Implemented in the development branch:
- Official Mojang version manifest lookup.
- Vanilla profile installation with separate instance folders and downloaded game assets/libraries.
- Initial offline launch support for Vanilla profiles (requires a locally installed compatible Java runtime; not yet verified end-to-end).
- Java runtime detection and version display.
- Import, listing and removal of local JAR mods and ZIP shader/resource packs.
- Persistent accent color setting.
- Isolated profile deletion.
- Forge version lookup and an initial Forge installer integration (not yet verified end-to-end).
- Windows NSIS installer build through GitHub Actions.

Not implemented or not yet verified end-to-end:
- Starting Forge profiles.
- Microsoft / Xbox / Minecraft account authentication.
- Automatic Java runtime installation.
- Full compatibility of launcher arguments across every Minecraft version.
- Microsoft account authentication and authenticated online play.
- End-to-end testing on a clean Windows machine.

Loader scope: Forge only. Fabric, NeoForge and Quilt are intentionally out of scope.

## Build

The GitHub Actions workflow **Build SUS Launcher for Windows** builds the Windows installer on pushes to the development branch. Download the installer from the workflow artifact after a successful run.

This is a development build. Microsoft authentication is required for authenticated online multiplayer access.
