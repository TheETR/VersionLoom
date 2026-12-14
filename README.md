<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/lockup-dark.svg">
    <img src=".github/assets/lockup-light.svg" alt="VersionLoom" width="450">
  </picture>
</h1>

<p align="center">
  <strong>One release for every Minecraft version your plugin or mod supports, built and kept up to date by GitHub Actions.</strong>
</p>

<p align="center">
  <a href="https://github.com/TheETR/VersionLoom/actions/workflows/selftest.yml">
    <img src="https://img.shields.io/github/actions/workflow/status/TheETR/VersionLoom/selftest.yml?style=for-the-badge&logo=githubactions&logoColor=white&label=Self-test" alt="Self-test status">
  </a>
  <a href="LICENSE">
    <img src="https://img.shields.io/badge/License-MIT-3DA639?style=for-the-badge" alt="MIT License">
  </a>
  <a href="https://github.com/TheETR/VersionLoom/releases">
    <img src="https://img.shields.io/github/downloads/TheETR/VersionLoom/total?style=for-the-badge&label=Downloads&color=555555" alt="Downloads">
  </a>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Plugins-Paper%20%7C%20Velocity-2E7DDE?style=for-the-badge" alt="Paper and Velocity plugins">
  <img src="https://img.shields.io/badge/Mods-Fabric%20%7C%20Quilt%20%7C%20NeoForge%20%7C%20Forge-DB8A00?style=for-the-badge" alt="Fabric, Quilt, NeoForge and Forge mods">
  <img src="https://img.shields.io/badge/Minecraft-every%20release%20version-62B47A?style=for-the-badge" alt="Every Minecraft release version">
</p>

<p align="center">
  <a href="#quick-start"><b>Quick start</b></a> ·
  <a href="docs/configuration.md"><b>Documentation</b></a> ·
  <a href="#faq"><b>FAQ</b></a> ·
  <a href="https://github.com/TheETR/VersionLoom/releases"><b>Releases</b></a>
</p>

<br>

VersionLoom builds your Minecraft plugin or mod for every Minecraft version it supports and publishes one GitHub release per version. It runs in GitHub Actions: once a day it checks what Mojang, Paper and Fabric have published, builds only what is new and keeps your Releases page in order. Players always find the jar for their Minecraft version, and you never touch a build matrix again.

```text
ConfigStackMC v1.1.0, MC 26.1–26.1.2 (latest)
ConfigStackMC v1.1.0, MC 1.21–1.21.1 (latest)
ConfigStackMC v1.1.0, MC 1.20.5–1.20.6 (latest)
...
```

<p align="center"><sub><i>Release titles VersionLoom writes for <a href="https://github.com/TheETR/ConfigStackMC">ConfigStackMC</a>, one per group of Minecraft versions that share a jar.</i></sub></p>

## Highlights

- **Every version, one config file.** Paper, Velocity, Fabric, Quilt, NeoForge and Forge, from the oldest version you support to the newest release.
- **Cheap to run.** One backfill, then a daily check of a few seconds with no Java and no Gradle. Builds start only when something is missing.
- **Honest grouping.** Neighbouring versions share a release only when their jars are the same code, and a release never spans a gap.
- **Tested on a real server.** With [`[smoke]`](docs/server-test.md), each new jar is started on Paper or Fabric before it is released. A jar that does not load is held back.
- **Out to the stores.** The same jars can go on to [Modrinth, CurseForge and Hangar](docs/uploads.md), each listed for exactly the versions it was built for.
- **Safe to repeat.** Every step can run again. A failed job leaves its versions for the next run, and a visible release always has its files.
- **A single Rust binary.** Runs as a GitHub Action or on your own machine.

## Quick start

**1. Describe your project** in `versionloom.toml` at the root of your repository:

```toml
name = "MyPlugin"

[version]
file = "build.gradle"
pattern = "version\\s*=\\s*'([^']+)'"

[[target]]
id = "paper"
platform = "paper"
build = "once"
minimum = "1.16.5"
jdk = 21
command = "./gradlew jar"
artifact = "build/libs/*.jar"
```

**2. Add the workflow.** Copy [src/workflow.yml](src/workflow.yml) to `.github/workflows/versionloom.yml`, or let VersionLoom write it:

```bash
versionloom workflow --uses TheETR/VersionLoom@main
```

**3. Run it.** Start the workflow once by hand with **dry_run** on and read the run summary. Then run it for real: that first run builds every version. From then on it runs every day by itself.

A full Paper and Fabric setup is in [examples/configstackmc](examples/configstackmc/versionloom.toml).

> [!NOTE]
> VersionLoom is young and built in the open. Its first user is [ConfigStackMC](https://github.com/TheETR/ConfigStackMC), whose Releases page is the best place to see what it produces. Issues and pull requests are welcome.

## How it works

```text
check ──► build (only if something is missing) ──► publish
 │          one job per batch of versions            create / update releases,
 │          (8 per job by default, same JDK)          refresh titles, move Latest
 │          with [smoke]: start each new jar
 │          on a real server
 └─ asks Mojang, Paper, Fabric and your releases; no Java, no Gradle
```

GitHub bills every job rounded up to a whole minute, so VersionLoom builds several Minecraft versions one after another in one job instead of one job per version. Measured on ConfigStackMC (Paper 1.13 and up, Fabric 1.14.4 and up):

| Run | Jobs | Time |
|:--|:--|:--|
| Daily check, nothing new | 1 | a few seconds of work, billed as 1 minute |
| First backfill, 46 builds | 1 check, 7 build, 1 publish | about 8 minutes end to end |
| Pull request check, 12 versions | 1 | about 8 to 9 minutes |

The full picture, including how releases are named, grouped and updated, is in [How it works](docs/how-it-works.md).

## Documentation

| Page | What is in it |
|:--|:--|
| [Configuration](docs/configuration.md) | Every key of `versionloom.toml`, the loaders, placeholders and version conditions |
| [Server test](docs/server-test.md) | Starting each new jar on a real Paper or Fabric server before release |
| [Uploads](docs/uploads.md) | Sending jars to Modrinth, CurseForge and Hangar |
| [Compatibility table](docs/compatibility-table.md) | A table of versions and jars in your README, kept up to date |
| [How it works](docs/how-it-works.md) | Runs, grouping, naming, costs and limitations |
| [Reference](docs/reference.md) | Action inputs and outputs, and every command of the CLI |

## How it compares

VersionLoom covers one step of a multi-version project: deciding what to build, building it and keeping the releases in order. It works alongside the tools you may already use.

| Tool | What it does | How it fits with VersionLoom |
|:--|:--|:--|
| Stonecutter, Architectury and other preprocessors | Let one codebase compile for many Minecraft versions and loaders | They make your code build for a version; VersionLoom decides which versions to build, builds them and releases them. Use them together. |
| [mc-publish](https://github.com/Kir-Antipov/mc-publish) and similar upload actions | Upload jars you already built, for the game versions you list | VersionLoom finds the versions itself and lists each jar for exactly the versions it was built for. `versionloom modrinth` can feed another uploader. |
| A hand-written build matrix | Builds the versions you listed when you wrote it | Needs editing for every new Minecraft version, rebuilds everything on each run and puts each jar in its own release. |

## FAQ

#### Does VersionLoom port my code to new Minecraft versions?

No. It runs your build for each version. If your code uses something a version does not have, that build fails and the release says so. Projects that span many versions usually keep small compatibility code on their side; ConfigStackMC uses a `//#if MC >= 1.20.5` preprocessor in its Gradle build.

#### What happens when Mojang releases a new version?

The next daily check sees it, builds your project for it and publishes the release. If the jar is the same code as its neighbour's, the version joins that release instead. A hotfix whose Fabric API or Paper build is not out yet waits up to `wait_days` for it.

#### How much of my Actions time does it use?

On a normal day, one job of a few seconds. A new Minecraft version adds a build job of a few minutes. See the table under [How it works](#how-it-works).

#### Are snapshots and pre-releases built?

No. Only full releases are built.

#### I changed my code. How do older Minecraft versions get it?

Raise your plugin version. Every Minecraft version is then built again from the same source, and the releases of the older plugin version stay as they are.

#### Can I keep my old releases?

Yes. `versionloom legacy` puts `[Legacy]` in front of releases made before VersionLoom and points each to its new release. Tags and files are never touched, and it is a dry run unless you pass `--apply`.

## Used by

| Project | What it ships |
|:--|:--|
| [ConfigStackMC](https://github.com/TheETR/ConfigStackMC) | Paper plugin for 1.13 and up, Fabric mod for 1.14.4 and up |

Using VersionLoom in your project? Open an issue or a pull request to add it here.

## Contributing

Found a version where a release is wrong? Open an issue with the release name and your Minecraft version. Bug fixes and new platforms are welcome as pull requests.

```bash
cargo test
```

The **Self-test** workflow runs the unit tests, a read-only plan for ConfigStackMC against live data and an end-to-end run with a tiny Paper plugin and Fabric mod ([tests/fixture](tests/fixture)): real builds, a real server for each version, real releases under `selftest-` tags, and their removal at the end. On push in a public repository that last part is a dry run, so watchers get no notifications for test releases. When `Cargo.toml` has a version with no release yet and everything passed, it releases the VersionLoom binaries for Linux, macOS and Windows.

## Acknowledgements

VersionLoom reads the public version data of Mojang, PaperMC, FabricMC, QuiltMC, NeoForged and MinecraftForge. It would not be possible without them.

## License

VersionLoom is released under the [MIT License](LICENSE).
