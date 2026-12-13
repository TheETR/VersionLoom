package dev.versionloom.fixture;

import org.bukkit.plugin.java.JavaPlugin;

public final class FixturePlugin extends JavaPlugin {
    @Override
    public void onEnable() {
        getLogger().info("VersionLoom fixture loaded");
    }
}
