# Minecraft 1.10.2 launcher migration plan

## Product target

Rustoria's user-facing target is now an Android launcher workflow for **Minecraft Java 1.10.2 + Forge + per-version mods**, with ARMv7 as a first-class target. The independent Rust voxel prototype is not a substitute for Minecraft and must not be presented as playable Minecraft.

## Compatibility boundary

A complete rewrite of Minecraft Java or Forge in Rust is not a realistic way to preserve compatibility with existing 1.10.2 Forge mods. Those mods are Java bytecode and depend on Forge/Minecraft Java APIs and a Java runtime. Replacing that runtime or API surface with Rust would make ordinary Forge mods unusable.

The compatible architecture is therefore:

- **Rust owns launcher services:** version/profile state, download planning, SHA-1/size verification, bounded concurrent downloads, install transactions, mod inventory and compatibility metadata, storage orchestration, launch argument assembly, process/log supervision where Android permits, and performance telemetry.
- **Java/JVM remains the game compatibility runtime:** Minecraft 1.10.2, Forge, and Java mods execute as Java. Android lifecycle and the platform bridge remain Java/Kotlin where Android requires them.
- **Rendering/input compatibility is a separate gate:** desktop OpenGL expectations must be mapped to an Android-supported translation layer/backend. A working JVM alone does not prove the game can render or accept input.
- **No proprietary game code or assets are copied into this repository.** Obtain game files only through permitted official download flows and respect the applicable Minecraft/Mojang terms. Forge and third-party mod distribution/licensing must be handled independently.

## Target profile layout

Keep each Minecraft version isolated. The initial profile is:

- Minecraft version: `1.10.2`
- Loader: Forge for Minecraft 1.10.2 (exact recommended build to be pinned after compatibility testing)
- Java runtime: Java 8 compatible with the Android ARMv7 target
- Mods: a dedicated `versions/1.10.2-forge/mods/` or equivalent profile-owned directory
- Logs: profile-specific launcher and game logs
- Backups: preserve existing user data; updates must not erase worlds, options, screenshots, or mods

Do not share a mods directory between incompatible game versions.

## Ordered implementation gates

1. **Stabilize SAF and diagnostics**
   - Capture emulator logcat and DocumentsUI hierarchy on failure.
   - Verify real folder-picker discovery, persisted grants, read/write, rename/delete behavior, permission revocation, and recovery.
2. **Create Rust launcher core**
   - Version/profile data model and validated paths.
   - Official version-manifest parsing and download plan.
   - Bounded downloads with length/hash verification and resumable/error-safe staging.
   - Atomic install/rollback so incomplete downloads never become active.
3. **Add Java 8 runtime management**
   - Identify a redistributable ARMv7 Android Java 8 runtime with compatible licensing.
   - Verify executable/native ABI, JNI integration, memory limits, and process lifecycle on the target device.
4. **Install Minecraft 1.10.2**
   - Resolve official version metadata, client JAR, libraries, assets, and natives.
   - Verify every downloaded artifact before activation.
   - Keep user-owned files untouched during repair/reinstall.
5. **Install and validate Forge**
   - Pin a compatible Forge 1.10.2 build.
   - Reproduce its required installer/profile metadata and library layout.
   - Handle legacy installer assumptions and network failures without corrupting the profile.
6. **Build the Mods manager**
   - Per-profile mods directory, add/remove/enable/disable, duplicate detection, version/loader compatibility, dependency/conflict warnings, and rollback.
   - Never promise that an arbitrary mod is compatible solely because its JAR downloaded.
7. **Implement the Play pipeline**
   - Preflight runtime/profile/files, assemble launch arguments, start the Java game process, capture logs, report exit reasons, and cleanly stop.
   - Add Android-compatible OpenGL translation and touch/input integration; this is a distinct high-risk compatibility milestone.
8. **Device acceptance**
   - Launch vanilla 1.10.2, then Forge 1.10.2 without mods, then a small known-compatible mod set, then the user's larger mod set.
   - Test memory pressure, thermal throttling, world persistence, and repeated launches on the actual ARMv7 phone.

## Current truth

The repository currently has an early Rust voxel-engine prototype, Android SAF storage code, JNI/GLES preview code, and a basic Android shell. It does **not** yet contain the Minecraft Java runtime, version installer, Forge installer/profile integration, game process controller, mod manager, or playable Minecraft launch path. The new navigation drawer and Play entry are UI scaffolding only; the Play action must not claim to launch the game until the runtime gates above are implemented and tested.
