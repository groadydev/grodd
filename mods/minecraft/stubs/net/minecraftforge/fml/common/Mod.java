// Only to compile against. The real one comes with the loader.
package net.minecraftforge.fml.common;
@java.lang.annotation.Retention(java.lang.annotation.RetentionPolicy.RUNTIME) @java.lang.annotation.Target(java.lang.annotation.ElementType.TYPE)
public @interface Mod { String value(); String modid(); String name(); String version(); String acceptedMinecraftVersions(); String acceptableRemoteVersions(); boolean clientSideOnly(); }
