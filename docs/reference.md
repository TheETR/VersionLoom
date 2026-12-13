# Reference

[README](../README.md) · [Configuration](configuration.md) · [Uploads](uploads.md) · [Server test](server-test.md) · [Compatibility table](compatibility-table.md) · [How it works](how-it-works.md) · [Reference](reference.md)

## Action reference

Every job calls the same action with a different `command`. The workflow that `versionloom workflow` writes already passes the right inputs; this table is for custom workflows.

| Input | Used by | Meaning |
|:--|:--|:--|
| `command` | all | `check`, `build`, `publish`, `upload`, `table`, `legacy`, `modrinth` or `validate` |
| `config` | all | Path of the project config (default `versionloom.toml`) |
| `rebuild` | check | Minecraft versions to build again, comma-separated, or `all` |
| `plan` | check, publish | The plan file |
| `batch` | build | The matrix entry, as JSON (`toJSON(matrix)`) |
| `out` | build | Folder for the built jars and result files |
| `results` | publish | Folder with the build jobs' output |
| `dry-run` | check, publish, upload, table | Change nothing, only show what would change |
| `apply` | legacy | Change the releases (otherwise a dry run) |
| `token` | all | Token for the GitHub API (default `github.token`) |
| `modrinth-token`, `curseforge-token`, `hangar-token` | upload, check | The stores' tokens, from your secrets |

| Output | From | Meaning |
|:--|:--|:--|
| `has_work` | check | `true` when this run has anything to build or change |
| `build_count` | check | Number of build jobs |
| `matrix` | check | The build jobs, for `strategy.matrix` |

If you keep a copy of VersionLoom in a private repository, the repositories that use it have to be allowed to: in VersionLoom's repository, **Settings → Actions → General → Access → Accessible from repositories owned by the user**.

## Command line

The same binary runs locally. Download it for your system from [Releases](https://github.com/TheETR/VersionLoom/releases), or build it with `cargo build --release` (the binary is `target/release/versionloom`).

| Command | What it does |
|:--|:--|
| `versionloom check [--rebuild 1.21.4,26.2\|all] [--ci]` | Decides what to build; writes the plan and the Actions outputs `has_work`, `build_count`, `matrix`. `--ci` plans the `[ci]` versions instead. |
| `versionloom build --batch '<json>' [--no-smoke]` | Builds one batch; a failing version does not stop the others. Then runs the server tests of `[smoke]`, unless `--no-smoke`. |
| `versionloom build --all --plan … [--strict]` | Builds every batch of a plan in one go; `--strict` fails if any version failed. |
| `versionloom publish --plan … --results … [--dry-run]` | Creates and updates releases from the results. |
| `versionloom upload [--dry-run] [--all]` | Sends new jars to the stores in `[upload]`; `--all` includes older plugin versions. |
| `versionloom table [--dry-run]` | Updates the compatibility table in the README. |
| `versionloom legacy [--apply] [--before DATE]` | Labels releases from before VersionLoom. |
| `versionloom modrinth [--all]` | Prints Modrinth-ready metadata of the releases. |
| `versionloom validate` | Reads `versionloom.toml` and reports problems. |
| `versionloom workflow --uses OWNER/REPO@REF` | Writes the workflow for a project. |
