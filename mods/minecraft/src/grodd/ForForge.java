package grodd;

/** Forge for Minecraft 1.8 and later. The old ones read modid, the newer ones value. */
@net.minecraftforge.fml.common.Mod(value = "grodd", modid = "grodd", name = "Grodd", version = "1.0", acceptedMinecraftVersions = "*", acceptableRemoteVersions = "*", clientSideOnly = true)
public final class ForForge {
    public ForForge() { Grodd.start(); }
}
