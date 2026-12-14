#!/usr/bin/env bash
# VersionLoom by TheETR (https://github.com/TheETR/VersionLoom). MIT License, see LICENSE.
#
# Builds a tiny test plugin or mod for the self-test's loader servers, with javac and jar only.
# The loader's annotation or base class is a stub that is compiled against and left out of the jar;
# on the server the real one is used.
#
#   build.sh PLATFORM MINECRAFT JDK_HOME
#
# PLATFORM is folia, velocity, quilt, neoforge or forge; the jar goes to out/PLATFORM/.
set -euo pipefail
platform=$1 mc=$2 jdk=$3
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/stub" "$work/src/dev/versionloom/loaders" "$work/classes"
out="$here/out/$platform"
rm -rf "$out" && mkdir -p "$out"

# Java 8 bytecode runs on every server from Minecraft 1.12.2 to today.
release=8
stub() { # file, source
  mkdir -p "$work/stub/$(dirname "$1")"
  printf '%s\n' "$2" > "$work/stub/$1"
}
main() { printf '%s\n' "$1" > "$work/src/dev/versionloom/loaders/Fixture.java"; }
older_than() { [ "$(printf '%s\n%s\n' "$mc" "$1" | sort -V | head -n 1)" = "$mc" ] && [ "$mc" != "$1" ]; }

case "$platform" in
  folia)
    stub org/bukkit/plugin/java/JavaPlugin.java 'package org.bukkit.plugin.java; public abstract class JavaPlugin { }'
    main 'package dev.versionloom.loaders; public class Fixture extends org.bukkit.plugin.java.JavaPlugin { }'
    printf 'name: VersionLoomLoaders\nmain: dev.versionloom.loaders.Fixture\nversion: 0.1.0\napi-version: "1.20"\nfolia-supported: true\n' > "$work/classes/plugin.yml"
    ;;
  velocity)
    main 'package dev.versionloom.loaders; public class Fixture { public Fixture() { System.out.println("VersionLoom loaders fixture loaded"); } }'
    printf '{"id":"vlloaders","name":"VersionLoom Loaders","version":"0.1.0","main":"dev.versionloom.loaders.Fixture","dependencies":[]}\n' > "$work/classes/velocity-plugin.json"
    ;;
  quilt)
    main 'package dev.versionloom.loaders; public class Fixture { }'
    printf '{"schema_version":1,"quilt_loader":{"group":"dev.versionloom","id":"vlloaders","version":"0.1.0","intermediate_mappings":"net.fabricmc:intermediary","depends":[{"id":"minecraft","versions":"=%s"}]}}\n' "$mc" > "$work/classes/quilt.mod.json"
    ;;
  neoforge | forge)
    package=net.minecraftforge.fml.common
    [ "$platform" = neoforge ] && package=net.neoforged.fml.common
    stub "${package//.//}/Mod.java" "package $package; import java.lang.annotation.*; @Retention(RetentionPolicy.RUNTIME) @Target(ElementType.TYPE) public @interface Mod { String value() default \"\"; String modid() default \"\"; String name() default \"\"; String version() default \"\"; }"
    mkdir -p "$work/classes/META-INF"
    if [ "$platform" = forge ] && older_than 1.13; then
      main "package dev.versionloom.loaders; @$package.Mod(modid = \"vlloaders\", name = \"VersionLoom Loaders\", version = \"0.1.0\") public class Fixture { }"
      printf '[{"modid":"vlloaders","name":"VersionLoom Loaders","version":"0.1.0","mcversion":"%s"}]\n' "$mc" > "$work/classes/mcmod.info"
    else
      main "package dev.versionloom.loaders; @$package.Mod(\"vlloaders\") public class Fixture { public Fixture() { System.out.println(\"VersionLoom loaders fixture loaded\"); } }"
      file=mods.toml
      [ "$platform" = neoforge ] && ! older_than 1.20.5 && file=neoforge.mods.toml
      printf 'modLoader="javafml"\nloaderVersion="[1,)"\nlicense="MIT"\n[[mods]]\nmodId="vlloaders"\nversion="0.1.0"\ndisplayName="VersionLoom Loaders"\n' > "$work/classes/META-INF/$file"
      printf '{"pack":{"description":"VersionLoom Loaders","pack_format":15}}\n' > "$work/classes/pack.mcmeta"
    fi
    ;;
  *) echo "unknown platform $platform" >&2; exit 2 ;;
esac

"$jdk/bin/javac" --release "$release" -nowarn -Xlint:-options -d "$work/classes" -sourcepath "$work/stub" "$work/src/dev/versionloom/loaders/Fixture.java"
# The stubs were compiled too; they stay out of the jar.
find "$work/classes" -mindepth 1 -maxdepth 1 -type d ! -name dev ! -name META-INF -exec rm -rf {} +
"$jdk/bin/jar" --create --file "$out/vlloaders-$platform-$mc.jar" -C "$work/classes" .
echo "built $out/vlloaders-$platform-$mc.jar"
