# Rustoria standalone game product direction

## Product identity

Rustoria is a standalone Minecraft-like voxel sandbox game for Android, targeting 1.10.2-era gameplay conventions with its own clean-room Rust implementation. It is not a Minecraft launcher and must not behave like one. Rust owns the world, simulation, block/item behavior, generation, player controller, gameplay rules, and renderer core; Java/Kotlin are limited to Android platform and UI/GLES glue.

The Android app icon is the game's entry point. Opening the app should take the player directly into the game flow, not to a version selector, account manager, installer, download dashboard, or developer status page.

## Launch behavior

- If a valid last-played world exists, validate its metadata and resume it directly into gameplay.
- If no world exists on first launch, perform only the minimum required first-run setup, create or let the player create the initial world, then enter gameplay.
- If a world cannot be resumed safely, show a focused recovery/error choice; never silently replace or discard it.
- Pause/resume and process recreation must preserve the active world session and release/recreate renderer resources safely.

## Player-facing structure

- Gameplay is the primary app experience.
- A small in-game pause menu may provide Resume, Save/Exit, and essential settings once those actions are truly implemented.
- A world catalogue or create-world screen is allowed only when the player explicitly needs to create, switch, or recover a world; it must not become a launcher dashboard.
- Version management, external game installation, launcher accounts, Modloaders, plugin runtimes, and external mod-installation workflows are out of scope. Features the player previously wanted from mods must ship as built-in Rust gameplay systems.

## Developer and diagnostic tools

- JNI smoke checks, SAF round-trip tests, renderer previews, memory counters, and debug controls are development tools, not game screens.
- Keep diagnostics behind instrumentation, debug builds, or a deliberate developer-only entry path.
- Do not expose test buttons or storage pickers as the normal first screen.
- Do not route the app icon to the current GLES preview as though it were playable gameplay. The preview is a renderer probe until it is replaced by a session-owned gameplay surface.

## Implementation sequence

1. Finish reliable world persistence and owned world-session lifecycle.
2. Build the session-owned gameplay surface and renderer.
3. Add player camera, movement, collision, and block interaction.
4. Implement safe direct resume of the last-played world from the app icon.
5. Add first-run world creation and focused recovery flows.
6. Move developer diagnostics out of the player-facing flow.
7. Validate the full launch/resume/save/reopen path on ARMv7 before release.

## Current limitation

The repository currently has a diagnostic-oriented MainActivity, a world catalogue, and a separate GLES gameplay prototype. The prototype now has a Rust-owned gameplay-frame path for touch movement/look, jump, block targeting, mining/placement, hotbar, HUD, inventory/crafting, pause state, and background save tickets. It is still an early prototype: the visual renderer is flat-color, UI is provisional, content is limited, and Android lifecycle/provider behavior has not passed the current emulator/device acceptance gates. Therefore the app icon must not yet be redirected to the prototype and advertised as finished gameplay. The entry-point refactor remains gated on a polished session-owned gameplay surface and verified launch/resume/save/reopen behavior.