import java.io.PrintStream;
import java.lang.reflect.InvocationHandler;
import java.lang.reflect.Proxy;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.HashMap;
import java.util.Map;
import java.util.Scanner;
import java.util.function.Predicate;
import net.minecraft.SharedConstants;
import net.minecraft.commands.Commands;
import net.minecraft.core.BlockPos;
import net.minecraft.core.LayeredRegistryAccess;
import net.minecraft.core.Registry;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.registries.Registries;
import net.minecraft.resources.Identifier;
import net.minecraft.resources.ResourceKey;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.RegistryLayer;
import net.minecraft.server.WorldLoader;
import net.minecraft.server.level.ChunkMap;
import net.minecraft.server.level.ServerChunkCache;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.packs.repository.ServerPacksSource;
import net.minecraft.server.permissions.PermissionSet;
import net.minecraft.tags.TagLoader;
import net.minecraft.util.Unit;
import net.minecraft.util.Util;
import net.minecraft.world.level.WorldDataConfiguration;
import net.minecraft.world.level.WorldGenLevel;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.chunk.ChunkGenerator;
import net.minecraft.world.level.chunk.status.WorldGenContext;
import net.minecraft.world.level.levelgen.NoiseBasedChunkGenerator;
import net.minecraft.world.level.levelgen.NoiseGeneratorSettings;
import net.minecraft.world.level.levelgen.WorldgenRandom;
import net.minecraft.world.level.levelgen.XoroshiroRandomSource;

/**
 * What vanilla's own features write, for the vectors of `crates/blazerod-worldgen/tests`:
 * each is placed over a ground made of a formula which the tests make too, in a level of
 * this program, with the generator of the Nether. Run by hand with the server jar and its
 * libraries on the class path:
 *
 * <pre>java -cp ... FeatureVectors.java [end] &lt; cases</pre>
 *
 * With `end`, the ground and the generator are those of the End.
 *
 * A case is `feature seed x y z`. For each, a line: the case, whether something was
 * placed, the random number drawn next, how many blocks differ from the ground, and the
 * digest of those blocks.
 */
public class FeatureVectors {
    static final Map<BlockPos, BlockState> written = new HashMap<>();

    static boolean END;

    static Block[] SOILS;
    static Block[] ODD;
    static Block[] THINGS;

    /** Blocks exist only once the game is bootstrapped. */
    static void blocks() {
        SOILS = new Block[] {Blocks.NETHERRACK, Blocks.CRIMSON_NYLIUM, Blocks.WARPED_NYLIUM, Blocks.SOUL_SAND};
        ODD = new Block[] {Blocks.LAVA, Blocks.BEDROCK, Blocks.NETHER_BRICKS, Blocks.SOUL_SAND, Blocks.BASALT, Blocks.CHEST};
        THINGS = new Block[] {Blocks.CRIMSON_ROOTS, Blocks.WARPED_FUNGUS, Blocks.OAK_SAPLING, Blocks.OAK_PLANKS, Blocks.GLOWSTONE, Blocks.NETHER_WART_BLOCK};
    }

    /** Rock under 64 with a varied top, air with a few things above, rock from 90 to 113. */
    static BlockState initial(int x, int y, int z) {
        long h = (x * 73428767L) ^ (y * 9122713L) ^ (z * 42317861L);
        int v = (int) Math.floorMod(h ^ (h >>> 13), 97L);
        if (END) {
            // End stone up to 60, with holes and some obsidian, and air above.
            if (y > 60) return v < 2 ? Blocks.OBSIDIAN.defaultBlockState() : Blocks.AIR.defaultBlockState();
            if (v < 5) return Blocks.AIR.defaultBlockState();
            return v < 8 ? Blocks.OBSIDIAN.defaultBlockState() : Blocks.END_STONE.defaultBlockState();
        }
        if (y < 64) {
            if (y == 63) {
                if (v < 6) return ODD[v].defaultBlockState();
                return SOILS[Math.floorMod(x >> 4, 4)].defaultBlockState();
            }
            if (v < 5) return Blocks.AIR.defaultBlockState();
            if (v < 7) return ODD[v % 6].defaultBlockState();
            return Blocks.NETHERRACK.defaultBlockState();
        }
        // A second floor of soil near the top of the generated land, with air over it.
        if (y == 113) return SOILS[Math.floorMod(x >> 4, 4)].defaultBlockState();
        if (y > 113) return Blocks.AIR.defaultBlockState();
        if (y < 90) {
            if (v < 4) return THINGS[v + (y % 3)].defaultBlockState();
            return Blocks.AIR.defaultBlockState();
        }
        return v < 3 ? Blocks.GLOWSTONE.defaultBlockState() : Blocks.NETHERRACK.defaultBlockState();
    }

    static boolean outside(BlockPos pos) {
        return pos.getY() < 0 || pos.getY() >= 256;
    }

    static BlockState get(BlockPos pos) {
        if (outside(pos)) return Blocks.VOID_AIR.defaultBlockState();
        BlockState state = written.get(pos);
        return state != null ? state : initial(pos.getX(), pos.getY(), pos.getZ());
    }

    /** A server level which only says which generator it has, for the anchors of heights. */
    static ServerLevel server;

    static Object allocate(Class<?> type) throws Exception {
        var field = sun.misc.Unsafe.class.getDeclaredField("theUnsafe");
        field.setAccessible(true);
        return ((sun.misc.Unsafe) field.get(null)).allocateInstance(type);
    }

    static void set(Class<?> type, Object of, String name, Object value) throws Exception {
        var field = type.getDeclaredField(name);
        field.setAccessible(true);
        field.set(of, value);
    }

    static ServerLevel serverOf(ChunkGenerator generator) throws Exception {
        var context = new WorldGenContext(null, generator, null, null, null, null);
        var chunks = allocate(ChunkMap.class);
        set(ChunkMap.class, chunks, "worldGenContext", context);
        var source = allocate(ServerChunkCache.class);
        set(ServerChunkCache.class, source, "chunkMap", chunks);
        var level = (ServerLevel) allocate(ServerLevel.class);
        set(ServerLevel.class, level, "chunkSource", source);
        return level;
    }

    @SuppressWarnings("unchecked")
    static WorldGenLevel level() {
        InvocationHandler answer = (proxy, method, args) -> {
            switch (method.getName()) {
                case "getBlockState": return get((BlockPos) args[0]);
                case "getFluidState": return get((BlockPos) args[0]).getFluidState();
                case "isStateAtPosition": return ((Predicate<BlockState>) args[1]).test(get((BlockPos) args[0]));
                case "setBlock": {
                    if (outside((BlockPos) args[0])) return false;
                    written.put(((BlockPos) args[0]).immutable(), (BlockState) args[1]);
                    return true;
                }
                // The one which writes over it follows.
                case "destroyBlock":
                    if (args.length != 4) break;
                    written.put(((BlockPos) args[0]).immutable(), get((BlockPos) args[0]).getFluidState().createLegacyBlock());
                    return true;
                // The exit of a gateway is held by the tests of the feature alone.
                case "getBlockEntity": return null;
                case "getLevel": return server;
                case "getMinY": return 0;
                case "getHeight":
                    if (args == null || args.length == 0) return 256;
                    break;
            }
            if (method.isDefault()) return InvocationHandler.invokeDefault(proxy, method, args);
            throw new UnsupportedOperationException(method.toString());
        };
        return (WorldGenLevel) Proxy.newProxyInstance(FeatureVectors.class.getClassLoader(), new Class<?>[] {WorldGenLevel.class}, answer);
    }

    public static void main(String[] args) throws Exception {
        var out = new PrintStream(new java.io.FileOutputStream(java.io.FileDescriptor.out), false, "UTF-8");
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        blocks();
        END = args.length > 0 && args[0].equals("end");
        var repository = ServerPacksSource.createVanillaTrustedRepository();
        var packs = new WorldLoader.PackConfig(repository, WorldDataConfiguration.DEFAULT, false, true);
        var config = new WorldLoader.InitConfig(packs, Commands.CommandSelection.DEDICATED, PermissionSet.NO_PERMISSIONS);
        LayeredRegistryAccess<RegistryLayer> layers = Util.<LayeredRegistryAccess<RegistryLayer>>blockUntilDone(
            executor -> WorldLoader.load(
                config,
                context -> new WorldLoader.DataLoadOutput<>(Unit.INSTANCE, context.datapackDimensions()),
                (resources, managers, found, cookie) -> {
                    TagLoader.loadTagsForExistingRegistries(resources, RegistryLayer.createRegistryAccess().getLayer(RegistryLayer.STATIC))
                        .forEach(Registry.PendingTags::apply);
                    return found;
                },
                Util.backgroundExecutor(),
                executor)).get();
        RegistryAccess access = layers.compositeAccess();
        var settings = access.lookupOrThrow(Registries.NOISE_SETTINGS).getOrThrow(END ? NoiseGeneratorSettings.END : NoiseGeneratorSettings.NETHER);
        var generator = new NoiseBasedChunkGenerator(null, settings);
        var features = access.lookupOrThrow(Registries.FEATURE);
        server = serverOf(generator);
        WorldGenLevel level = level();
        var in = new Scanner(System.in);
        while (in.hasNext()) {
            String name = in.next();
            long seed = in.nextLong();
            var origin = new BlockPos(in.nextInt(), in.nextInt(), in.nextInt());
            var key = ResourceKey.create(Registries.FEATURE, Identifier.withDefaultNamespace(name));
            var feature = features.getOrThrow(key).value();
            written.clear();
            var random = new WorldgenRandom(new XoroshiroRandomSource(seed));
            boolean placed = feature.place(level, generator, random, origin);
            var changed = new ArrayList<BlockPos>();
            for (var entry : written.entrySet()) {
                BlockPos pos = entry.getKey();
                if (entry.getValue() != initial(pos.getX(), pos.getY(), pos.getZ())) changed.add(pos);
            }
            changed.sort(Comparator.<BlockPos>comparingInt(p -> p.getY()).thenComparingInt(p -> p.getZ()).thenComparingInt(p -> p.getX()));
            long digest = 0xcbf29ce484222325L;
            for (BlockPos pos : changed) {
                String line = pos.getX() + " " + pos.getY() + " " + pos.getZ() + " " + Block.getId(get(pos)) + "\n";
                for (char c : line.toCharArray()) digest = (digest ^ c) * 0x100000001b3L;
            }
            out.println(name + " " + seed + " " + origin.getX() + " " + origin.getY() + " " + origin.getZ()
                + " " + (placed ? 1 : 0) + " " + random.nextLong() + " " + changed.size() + " " + String.format("%016x", digest));
        }
        out.flush();
    }
}
