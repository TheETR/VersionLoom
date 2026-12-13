# Compatibility table

[README](../README.md) · [Configuration](configuration.md) · [Uploads](uploads.md) · [Server test](server-test.md) · [Compatibility table](compatibility-table.md) · [How it works](how-it-works.md) · [Reference](reference.md)

Put these two lines in your README where the table should go:

```markdown
<!-- versionloom:compatibility -->
<!-- /versionloom:compatibility -->
```

and add

```toml
[table]
# file = "README.md"
# credit = true                            # a small "Kept up to date by VersionLoom" line under it
```

After every release, the workflow's `table` step fills in one row per Minecraft version, newest first, with a ✓ for each target that has a jar and a link to its release. It commits the change to your default branch only when the table actually changed. Nothing outside the two markers is touched.
