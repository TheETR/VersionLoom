package dev.versionloom.fixture;

import net.fabricmc.api.ModInitializer;

public final class FixtureMod implements ModInitializer {
    @Override
    public void onInitialize() {
        System.out.println("VersionLoom fixture loaded");
    }
}
