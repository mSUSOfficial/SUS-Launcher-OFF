# SUS Launcher

SUS Launcher is a Windows-focused Minecraft Java launcher built with Tauri 2, Rust, React and TypeScript.

## Current development status

Implemented in the development branch:
- Official Mojang version manifest lookup.
- Vanilla profile installation with separate instance folders and downloaded game assets/libraries.
- Vanilla and Forge profile launch implementation with offline mode and optional Microsoft-account session refresh (requires a locally installed compatible Java runtime; end-to-end verification is still pending).
- Java runtime detection and version display.
- Import, listing and removal of local JAR mods and ZIP shader/resource packs.
- Persistent accent color setting.
- Isolated profile deletion.
- Official Forge version lookup and Forge client installation integration (not yet verified end-to-end).
- Microsoft device-code sign-in, Minecraft Java ownership/profile verification, multiple saved account entries, and refresh-token storage in Windows Credential Manager.
- Windows NSIS installer build through GitHub Actions.

Not implemented or not yet verified end-to-end:
- Full compatibility of Forge installers and inherited launch arguments across supported Minecraft versions.
- Automatic Java runtime installation.
- Full compatibility of launcher arguments across every Minecraft version.
- Real-account sign-in and authenticated online play on a clean Windows machine.
- End-to-end testing on a clean Windows machine.

Loader scope: Forge only. Fabric, NeoForge and Quilt are intentionally out of scope.

## Build

The GitHub Actions workflow **Build SUS Launcher for Windows** builds the Windows installer on pushes to the development branch. Download the installer from the workflow artifact after a successful run.

This is a development build. Microsoft authentication is required for authenticated online multiplayer access.
