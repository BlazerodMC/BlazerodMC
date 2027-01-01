import com.google.gson.JsonParser;
import com.mojang.serialization.JsonOps;
import io.netty.buffer.Unpooled;
import java.io.PrintWriter;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.HexFormat;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.TreeMap;
import net.minecraft.SharedConstants;
import net.minecraft.advancements.Advancement;
import net.minecraft.advancements.AdvancementHolder;
import net.minecraft.advancements.AdvancementNode;
import net.minecraft.advancements.AdvancementTree;
import net.minecraft.commands.Commands;
import net.minecraft.core.LayeredRegistryAccess;
import net.minecraft.network.RegistryFriendlyByteBuf;
import net.minecraft.resources.Identifier;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.RegistryLayer;
import net.minecraft.server.WorldLoader;
import net.minecraft.server.packs.repository.ServerPacksSource;
import net.minecraft.server.permissions.PermissionSet;
import net.minecraft.world.item.ItemStackTemplate;
import net.minecraft.util.Unit;
import net.minecraft.util.Util;
import net.minecraft.world.level.WorldDataConfiguration;

/**
 * Where vanilla places the advancements of the five tabs once brothers are in the order of
 * their names (its own order changes from one run to another),
 * for `crates/blazerod-game/src/advancements/places.txt`: a line a name, x and y. Run by hand
 * with the server jar and its libraries on the class path:
 *
 * <pre>java -cp ... AdvancementPlaces.java .ref/generated/data places.txt icons.txt</pre>
 *
 * <p>The second file is `advancements/icons.txt`: a line a name and the bytes of its icon as
 * `ItemStackTemplate.STREAM_CODEC` writes them.
 */
public class AdvancementPlaces {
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
        var ops = layers.compositeAccess().createSerializationContext(JsonOps.INSTANCE);

        var all = new TreeMap<String, AdvancementHolder>();
        for (String tab : new String[] {"story", "nether", "end", "adventure", "husbandry"}) {
            try (var files = Files.list(Path.of(args[0], "minecraft/advancement", tab))) {
                for (Path file : files.toList()) {
                    String name = tab + "/" + file.getFileName().toString().replace(".json", "");
                    var json = JsonParser.parseString(Files.readString(file)).getAsJsonObject();
                    // The places only look at the parent and the display: the criteria, which
                    // need the loot tables, are put aside.
                    json.add("criteria", JsonParser.parseString("{\"x\":{\"trigger\":\"minecraft:impossible\"}}"));
                    json.remove("requirements");
                    json.remove("rewards");
                    var read = Advancement.CODEC.parse(ops, json).getOrThrow();
                    all.put(name, new AdvancementHolder(Identifier.withDefaultNamespace(name), read));
                }
            }
        }
        // A parent before its children, and brothers by name: the order in which the server
        // here links them.
        var ordered = new ArrayList<AdvancementHolder>();
        for (var one : all.values()) {
            if (one.value().parent().isEmpty()) {
                follow(one, all, ordered);
            }
        }
        var tree = new AdvancementTree();
        tree.addAll(ordered);
        // Vanilla keeps the children of a node in a set ordered by identity, so that brothers
        // change places from one run to another: this program puts them in the order above.
        var held = AdvancementNode.class.getDeclaredField("children");
        held.setAccessible(true);
        for (var one : ordered) {
            var node = tree.get(one.id());
            var byName = new LinkedHashSet<AdvancementNode>();
            for (var other : ordered) {
                if (other.value().parent().filter(one.id()::equals).isPresent()) {
                    byName.add(tree.get(other.id()));
                }
            }
            held.set(node, byName);
        }
        tree.repositionNodes();
        try (var out = new PrintWriter(Files.newBufferedWriter(Path.of(args[1]), StandardCharsets.UTF_8))) {
            for (var name : all.keySet()) {
                AdvancementNode node = tree.get(Identifier.withDefaultNamespace(name));
                out.print("minecraft:" + name + " " + node.x() + " " + node.y() + "\n");
            }
        }
        var registries = layers.compositeAccess();
        try (var out = new PrintWriter(Files.newBufferedWriter(Path.of(args[2]), StandardCharsets.UTF_8))) {
            for (var name : all.keySet()) {
                var icon = all.get(name).value().display().orElseThrow().icon();
                var buffer = new RegistryFriendlyByteBuf(Unpooled.buffer(), registries);
                ItemStackTemplate.STREAM_CODEC.encode(buffer, icon);
                var bytes = new byte[buffer.readableBytes()];
                buffer.readBytes(bytes);
                out.print("minecraft:" + name + " " + HexFormat.of().formatHex(bytes) + "\n");
            }
        }
        System.exit(0);
    }

    static void follow(AdvancementHolder from, TreeMap<String, AdvancementHolder> all, List<AdvancementHolder> into) {
        into.add(from);
        for (var one : all.values()) {
            if (one.value().parent().filter(from.id()::equals).isPresent()) {
                follow(one, all, into);
            }
        }
    }
}
