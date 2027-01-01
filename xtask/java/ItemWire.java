import io.netty.buffer.Unpooled;
import java.io.PrintWriter;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.HexFormat;
import net.minecraft.SharedConstants;
import net.minecraft.commands.Commands;
import net.minecraft.core.LayeredRegistryAccess;
import net.minecraft.nbt.NbtOps;
import net.minecraft.nbt.TagParser;
import net.minecraft.network.RegistryFriendlyByteBuf;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.RegistryLayer;
import net.minecraft.server.WorldLoader;
import net.minecraft.server.packs.repository.ServerPacksSource;
import net.minecraft.server.permissions.PermissionSet;
import net.minecraft.util.Unit;
import net.minecraft.util.Util;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.WorldDataConfiguration;

/**
 * The bytes a client is sent for stacks: each line of the first file is a stack in SNBT, as a
 * file holds one, and comes out after a tab with what `ItemStack.OPTIONAL_STREAM_CODEC` writes
 * of it. Run by hand with the server jar and its libraries on the class path:
 *
 * <pre>java -cp ... ItemWire.java cases.snbt vectors.txt</pre>
 */
public class ItemWire {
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
        var registries = layers.compositeAccess();
        var ops = registries.createSerializationContext(NbtOps.INSTANCE);
        try (var out = new PrintWriter(Files.newBufferedWriter(Path.of(args[1]), StandardCharsets.UTF_8))) {
            for (String line : Files.readAllLines(Path.of(args[0]))) {
                var stack = ItemStack.CODEC.parse(ops, TagParser.parseCompoundFully(line)).getOrThrow();
                var buffer = new RegistryFriendlyByteBuf(Unpooled.buffer(), registries);
                ItemStack.OPTIONAL_STREAM_CODEC.encode(buffer, stack);
                var bytes = new byte[buffer.readableBytes()];
                buffer.readBytes(bytes);
                out.print(line + "\t" + HexFormat.of().formatHex(bytes) + "\n");
            }
        }
        System.exit(0);
    }
}
