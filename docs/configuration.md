# Configuration

[README](../README.md) · [Configuration](configuration.md) · [Uploads](uploads.md) · [Server test](server-test.md) · [Compatibility table](compatibility-table.md) · [How it works](how-it-works.md) · [Reference](reference.md)

This is ConfigStackMC's config, with every key it uses. Everything under `[release]` is optional and shows the defaults.

```toml
name = "ConfigStackMC"                     # used in titles and file names

[version]                                  # where the plugin version comes from
file = "build.gradle"
pattern = "version\\s*=\\s*'([^']+)'"      # or: value = "1.1.0"

[minecraft]
minimum = "1.13"                           # optional; maximum and exclude = [...] too

[release]                                  # all optional, these are the defaults
title = "{{name}} v{{version}}, MC {{span}}{{latest}}"
latest_label = " (latest)"
tag = "v{{version}}-mc{{first}}"
version_number = "{{version}}+mc{{first}}"
asset = "{{name}}-{{version}}-{{target}}-mc{{range}}.jar"
batch_size = 8                             # Minecraft versions per build job
max_builds_per_run = 0                     # cap a huge backfill per run; 0 = no cap

[[note]]                                   # extra text on releases whose versions match
when = "<1.20.5"
text = "Before Minecraft 1.20.5 a slot holds at most 64 items."

[[target]]
id = "paper"
platform = "paper"                         # paper | velocity | fabric | quilt | neoforge | forge | any
build = "once"                             # once | per-version
label = "Paper, Spigot or Purpur server"
install_to = "plugins/"
loaders = ["paper", "spigot", "bukkit", "purpur", "folia"]
minimum = "1.13"
jdk = 21
command = "./gradlew :paper:jar"
artifact = "paper/build/libs/*-paper.jar"
requirements = "Works on servers from Minecraft 1.13 up."

[[target]]
id = "fabric"
platform = "fabric"
build = "per-version"
label = "Fabric"
install_to = "mods/"
minimum = "1.14.4"
fabric_api = true                          # needs Fabric API for that exact version
wait_days = 14                             # how long a new hotfix may wait for it
jdk = "game"                               # the Java version Minecraft needs...
jdk_min = 21                               # ...but compile with at least this JDK
run_jdk = 25                               # also install this JDK and run the build tool on it
command = "./gradlew :{{project}}:build -PminecraftVersion={{minecraft}} -PfabricApiVersion={{fabric_api}} -PfabricLoaderVersion={{fabric_loader}} -PjavaVersion={{java}}"
artifact = "{{project}}/build/libs/*.jar"
exclude = ["*-sources.jar", "*-dev.jar"]
patch = "fabric.mod.json"                  # rewrite depends.minecraft for shared releases ("mods.toml" for NeoForge and Forge)

[[target.variant]]                         # values that depend on the Minecraft version
when = ">=26.1"
project = "fabric"
[[target.variant]]
when = "<26.1"
project = "fabric-legacy"
```

Each build job installs `jdk` (or, with `jdk = "game"`, the Java that Minecraft version needs, at least `jdk_min`) and then `run_jdk`, which becomes `JAVA_HOME` and runs Gradle. That matters because current Fabric Loom only runs on Java 25 while older Minecraft versions compile with 21. setup-java exposes each JDK as `JAVA_HOME_<version>_X64`, so a Gradle toolchain finds the compiling JDK with `-Porg.gradle.java.installations.fromEnv=JAVA_HOME_{{jdk}}_X64`.

A pull request check can build a few chosen versions without publishing anything. List them in `[ci]` and run `versionloom check --ci`, then `versionloom build --all --strict`, in one job that has every JDK the plan names. The newest version every target can build is added unless `newest = false`:

```toml
[ci]
versions = ["1.14.4", "1.20.5", "26.1"]   # e.g. both sides of every place where your code changes
```

`{{...}}` placeholders available in commands and texts: `name`, `version`, `minecraft`, `java` (what that Minecraft version needs), `jdk`, `target`, `fabric_api`, `fabric_loader`, `quilt_loader`, `neoforge`, `forge`, and any variant value. Release texts also get `span`, `range`, `first`, `last`, `list`, `latest`, `tag` and, for a missing jar, `reason`. An unknown placeholder is an error, so a typo never reaches a release page. Version conditions (`when`) look like `>=1.20.5`, `<26.1`, `==1.21` and can be combined: `>=1.14.4 <26.1`.

## Other loaders

Each platform finds what a Minecraft version needs in its own catalog and passes it to your build command:

| Platform | Ready for a Minecraft version when | Placeholders |
|:--|:--|:--|
| `paper` | Paper has a build for it | |
| `fabric` | Fabric supports it (and Fabric API is out, with `fabric_api = true`) | `fabric_loader`, `fabric_api` |
| `quilt` | Quilt supports it (and Fabric API is out, with `fabric_api = true`) | `quilt_loader`, `fabric_api` |
| `neoforge` | NeoForge has a stable build for it (or a beta, with `neoforge_beta = true`) | `neoforge` |
| `forge` | Forge has a recommended or latest build for it | `forge` |
| `velocity` | always; a proxy plugin is usually built `once` | |
| `any` | always; for anything else your command can build | |

A per-version NeoForge or Forge mod can use `patch = "mods.toml"`: when neighbouring Minecraft versions share one jar, VersionLoom sets the `minecraft` dependency's `versionRange` in `META-INF/neoforge.mods.toml` or `META-INF/mods.toml` to exactly those versions, the same way `fabric.mod.json` is handled for Fabric and Quilt.
