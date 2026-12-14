# Platforms

A `[[target]]` names its platform. The platform tells VersionLoom when a Minecraft version is ready to be built, what values to pass to your build command, which stores take the jar and how to test it on a server.

| Platform | Ready for a Minecraft version when | Placeholders | Server test |
|:--|:--|:--|:--|
| `paper` | Paper has a build for it | | Paper server |
| `folia` | Folia has a build for it | | Folia server |
| `velocity` | always; a proxy plugin is built `once` | | the newest Velocity, on Java 25 |
| `fabric` | Fabric supports it, and Fabric API is out (with `fabric_api = true`) | `fabric_loader`, `fabric_api`, `yarn` | Fabric server, with Fabric API |
| `quilt` | Quilt supports it, and Fabric API is out (with `fabric_api = true`) | `quilt_loader`, `fabric_api` | Quilt server |
| `neoforge` | NeoForge has a stable build for it (or a beta, with `neoforge_beta = true`) | `neoforge` | NeoForge server |
| `forge` | Forge has a recommended or latest build for it | `forge` | Forge server, back to 1.12.2 |
| `any` | always; for anything else your command can build | | none |

Every target also gets `minecraft`, `java` (the Java that Minecraft version needs), `jdk`, `name`, `version` and `target`, plus any value of a matching `[[target.variant]]`. A version that is not ready yet is retried by the next run. A brand new hotfix waits up to `wait_days` for its Fabric API or Paper build, so it can join its sibling's release instead of splitting off.

## Paper, Spigot and Purpur

A Bukkit-style plugin is usually one jar for many versions, so build it `once`. VersionLoom attaches that jar to every release whose Minecraft version has a Paper build. Name the servers it runs on in `loaders`, which go into the release notes and the store listings:

```toml
[[target]]
id = "paper"
platform = "paper"
build = "once"
loaders = ["paper", "spigot", "bukkit", "purpur"]
minimum = "1.13"
jdk = 21
command = "./gradlew :paper:build"
artifact = "paper/build/libs/*.jar"
```

## Folia

A plugin that supports Folia's regionised threading says so with `folia-supported: true` in its `plugin.yml`; Folia refuses to load it otherwise. There are two ways to release it:

- **The same jar as for Paper:** add `"folia"` to the Paper target's `loaders`. Nothing else changes.
- **Its own target** with `platform = "folia"`, when the Folia build differs. It is ready only for Minecraft versions Folia has a build for, and its server test runs on Folia itself.

## Velocity

A Velocity plugin does not depend on the Minecraft version, so build it `once`. It is tested once per run on the newest Velocity release, which needs Java 25 (set up by the workflow). For Hangar, name the Velocity versions it supports with `velocity_versions` under `[upload.hangar]`.

## Fabric

```toml
[[target]]
id = "fabric"
platform = "fabric"
build = "per-version"
minimum = "1.14.4"
fabric_api = true
jdk = "game"
jdk_min = 21
run_jdk = 25
command = "./gradlew build -Pminecraft_version={{minecraft}} -Pfabric_loader_version={{fabric_loader}} -Pfabric_api_version={{fabric_api}} -Pjava_version={{java}}"
artifact = "build/libs/*.jar"
exclude = ["*-sources.jar", "*-dev.jar"]
patch = "fabric.mod.json"
```

`{{fabric_api}}` is the newest Fabric API for exactly that Minecraft version; for old versions whose files name only the family (`+1.16`), Modrinth's listing decides which file fits. `{{yarn}}` is the newest Yarn build for it, for projects still on Yarn mappings. A command that uses `{{yarn}}` waits until Yarn is out.

Minecraft 26.1 and newer ship unobfuscated: current Fabric Loom (`net.fabricmc.fabric-loom`) builds them without mappings, and older versions need `net.fabricmc.fabric-loom-remap` with mappings. Keep them in two Gradle projects and pick one with a variant, as the [template](https://github.com/TheETR/VersionLoom-Template) does:

```toml
[[target.variant]]
when = ">=26.1"
project = "fabric"

[[target.variant]]
when = "<26.1"
project = "fabric-legacy"
```

## Quilt

The same as Fabric, with `{{quilt_loader}}` in place of `{{fabric_loader}}`. With `fabric_api = true`, `{{fabric_api}}` is the Fabric API to build against (Quilt runs Fabric mods and Fabric API). The server test installs the Quilt server with the official installer.

## NeoForge

```toml
[[target]]
id = "neoforge"
platform = "neoforge"
build = "per-version"
minimum = "1.20.4"
jdk = "game"
command = "./gradlew build -Pminecraft_version={{minecraft}} -Pneo_version={{neoforge}}"
artifact = "build/libs/*.jar"
patch = "mods.toml"
```

`{{neoforge}}` is the newest stable NeoForge build for that Minecraft version. Some versions only ever get betas; set `neoforge_beta = true` to build against them. `patch = "mods.toml"` makes a jar shared by neighbouring versions name exactly those versions in its `minecraft` dependency, in `META-INF/neoforge.mods.toml` or `META-INF/mods.toml`.

## Forge

The same as NeoForge, with `{{forge}}`: the recommended Forge build for that Minecraft version, or the latest one where there is no recommended build. Forge mods back to 1.12.2 are tested on a real server; for versions before 1.13 the mod id comes from `mcmod.info`.

## Anything else

`platform = "any"` builds whatever your command builds, for every Minecraft version in range. There is no catalog to say when a version is ready, no server test and no store-specific checks.
