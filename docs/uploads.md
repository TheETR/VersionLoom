# Uploading to Modrinth, CurseForge and Hangar

[README](../README.md) · [Configuration](configuration.md) · [Uploads](uploads.md) · [Server test](server-test.md) · [Compatibility table](compatibility-table.md) · [How it works](how-it-works.md) · [Reference](reference.md)

Add the stores you want, and the workflow's `upload` step sends every new jar after it is released. Each store gets the jar's Minecraft versions and loaders, the release notes as the changelog, and a version number from the release.

```toml
[upload.modrinth]
project = "my-plugin"                      # slug or id
# targets = ["paper", "fabric"]            # default: every target the store takes
# channel = "release"                      # release | beta | alpha
# featured = false
[[upload.modrinth.dependency]]
project = "fabric-api"
type = "required"                          # required | optional | incompatible | embedded
targets = ["fabric"]

[upload.curseforge]                        # mods only (Fabric, Quilt, NeoForge, Forge)
project = 123456                           # the numeric project id

[upload.hangar]                            # Paper and Velocity plugins
project = "MyPlugin"
# velocity_versions = ["3.4"]              # needed for a Velocity target
# channel = "Release"
```

The tokens go in your repository's secrets (**Settings → Secrets and variables → Actions**): `MODRINTH_TOKEN` (a Modrinth personal access token that may create versions), `CURSEFORGE_TOKEN` (from your CurseForge account's API tokens page) and `HANGAR_TOKEN` (a Hangar API key). A store without its secret is skipped with a warning, so you can add them one at a time.

- **A jar built once** (a universal Paper plugin) goes up once per plugin version. When a new Minecraft version arrives, Modrinth's entry is changed to list it too; CurseForge and Hangar cannot change a file's versions afterwards, so their entry keeps the versions it had until the next plugin version.
- **A per-version jar** goes up once per release. If a hotfix later joins that release, the rewritten jar goes up as a new file.
- **What was sent is remembered** in the release's hidden info, so a run never sends the same file twice, and the daily check starts a run when a store is still waiting for a file.
- **Version numbers** default to the release's version number for per-version jars and the plugin version for jars built once; with more than one target per store, the target is added (`1.1.0+mc1.21-fabric`). `version = "..."` sets your own, with the same placeholders as release texts plus `target` and `label`.
- **Try it first:** run the workflow by hand with **dry_run**, or `versionloom upload --dry-run` locally, to see every file and what each store would get. To try real uploads without touching your project, Modrinth has a staging server: set `MODRINTH_API_URL=https://staging-api.modrinth.com/v2`.

Uploads are never retried automatically within a run, because a retried upload could land twice. A file that failed is simply sent again by the next run.
