# Server test

[README](../README.md) · [Configuration](configuration.md) · [Uploads](uploads.md) · [Server test](server-test.md) · [Compatibility table](compatibility-table.md) · [How it works](how-it-works.md) · [Reference](reference.md)

A build that compiles can still fail when the server loads it. Add this to have VersionLoom start a real server with each new jar first:

```toml
[smoke]
eula = true                                # accepts the Minecraft EULA (https://aka.ms/MinecraftEULA) for the test servers
# targets = ["paper", "fabric"]            # default: every Paper and Fabric target
# when = ">=1.16"                          # only these Minecraft versions
# parallel = 2                             # servers at the same time in one build job
# memory = "2G"                            # Java heap for one server
# timeout = 300                            # seconds a server may take to start
# block = true                             # a jar that does not load is not released
```

- **Only what is new.** Each build job starts one server per Minecraft version it just built a jar for. A Paper plugin built once is started on every Minecraft version it is new for. On a normal day nothing is new, so nothing starts.
- **What counts as loaded:** Paper printed `Enabling <your plugin>`, or Fabric Loader listed your mod id, the server printed `Done`, and nothing reported an error while loading it. Then VersionLoom sends `stop`.
- **A quick, quiet server:** a flat world without structures or mobs, offline mode, a small view distance. Fabric targets with `fabric_api = true` get the Fabric API they were built against (for older Fabric API releases, whose Maven jar only lists its modules, each module is put in the mods folder).
- **Each server runs on the Java its Minecraft version asks for.** The workflow installs those Java versions in the build job.
- **Downloads are cached.** Paper, the Fabric server launcher and the Minecraft server they download are kept in the Actions cache, so running the same job again starts at once.
- **When a test fails,** that version's release waits, as if its build had failed, and the job summary shows the reason. The job log shows the part of the server log around the problem, and the whole log is in the build job's artifact under `server-tests/`. With `block = false` the result is only reported.

What it costs, measured in VersionLoom's own self-test on GitHub's standard runner (Minecraft 1.20.4 to 1.21.1): one server takes 30 to 50 seconds on Paper and 27 to 57 seconds on Fabric, from starting Java until it has stopped, including the first download of the Minecraft server. Two at a time, five versions add about two minutes to a build job. A new Minecraft version therefore adds about a minute per target, and a first backfill of 40 versions roughly 15 minutes per target.
