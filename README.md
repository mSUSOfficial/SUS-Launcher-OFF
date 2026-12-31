# SUS Launcher

SUS Launcher is a Windows-focused Minecraft Java launcher built with Tauri 2, Rust, React and TypeScript.

## Current development status

Implemented in the development branch:
- Official Mojang version manifest lookup.
- Vanilla profile installation with separate instance folders and downloaded game assets/libraries.
- Java runtime detection and version display.
- Offline-mode launch command for installed profiles (requires a compatible Java installation).
- Import of local JAR mods and ZIP shader/resource packs into a selected profile folder.
- Persistent accent color setting.
- Windows NSIS installer build through GitHub Actions.

Not implemented or not yet verified end-to-end:
- Microsoft / Xbox / Minecraft account authentication.
- Automatic Java runtime installation.
- Forge, Fabric, NeoForge and Quilt installation.
- Full compatibility of launcher arguments across every Minecraft version.
- In-launcher browsing, updating and removal of add-ons.
- End-to-end testing on a clean Windows machine.

## Build

The GitHub Actions workflow **Build SUS Launcher for Windows** builds the Windows installer on pushes to the development branch. Download the installer from the workflow artifact after a successful run.

This is a development build. Offline launch is not equivalent to Microsoft authentication and does not provide authenticated online multiplayer access.
