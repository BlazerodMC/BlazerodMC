import java.io.PrintWriter;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import net.minecraft.SharedConstants;
import net.minecraft.commands.Commands;
import net.minecraft.core.LayeredRegistryAccess;
import net.minecraft.nbt.NbtOps;
import net.minecraft.nbt.TagParser;
import net.minecraft.network.chat.ComponentSerialization;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.RegistryLayer;
import net.minecraft.server.WorldLoader;
import net.minecraft.server.packs.repository.ServerPacksSource;
import net.minecraft.server.permissions.PermissionSet;
import net.minecraft.util.Unit;
import net.minecraft.util.Util;
import net.minecraft.world.level.WorldDataConfiguration;

/**
 * Whether vanilla reads each text component: a line of the first file is a value in SNBT, and
 * comes out after `1` or `0` and a tab. Run by hand with the server jar and its libraries on the
 * class path:
 *
 * <pre>java -cp ... TextVerdicts.java texts.snbt verdicts.txt</pre>
 */
public class TextVerdicts {
    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        var repository = ServerPacksSource.createVanillaTrustedRepository();
        var packs = new WorldLoader.PackConfig(repository, WorldDataConfiguration.DEFAULT, false, true);
        var config = new WorldLoader.InitConfig(packs, Commands.CommandSelection.DEDICATED, PermissionSet.NO_PERMISSIONS);
        LayeredRegistryAccess<RegistryLayer> layers = Util.<LayeredRegistryAccess<RegistryLayer>>blockUntilDone(
            executor -> WorldLoader.load(
                config,
                context -> new WorldLoader.DataLoadOutput<>(Unit.INSTANCE, context.datapackDimensions()),
                (resources, managers, registries, cookie) -> registries,
                Util.backgroundExecutor(),
                executor)).get();
        var ops = layers.compositeAccess().createSerializationContext(NbtOps.INSTANCE);
        var parser = TagParser.create(NbtOps.INSTANCE);
        try (var out = new PrintWriter(Files.newBufferedWriter(Path.of(args[1]), StandardCharsets.UTF_8))) {
            for (String line : Files.readAllLines(Path.of(args[0]))) {
                boolean read;
                try {
                    read = ComponentSerialization.CODEC.parse(ops, parser.parseFully(line)).isSuccess();
                } catch (Exception refused) {
                    read = false;
                }
                out.print((read ? "1\t" : "0\t") + line + "\n");
            }
        }
        System.exit(0);
    }
}
