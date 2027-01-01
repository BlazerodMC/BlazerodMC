import java.io.PrintStream;
import java.lang.reflect.InvocationHandler;
import java.lang.reflect.Proxy;
import java.nio.file.*;
import java.util.*;
import java.util.function.Predicate;
import net.minecraft.SharedConstants;
import net.minecraft.commands.Commands;
import net.minecraft.core.*;
import net.minecraft.core.registries.Registries;
import net.minecraft.server.*;
import net.minecraft.server.level.*;
import net.minecraft.server.packs.repository.ServerPacksSource;
import net.minecraft.server.permissions.PermissionSet;
import net.minecraft.tags.TagLoader;
import net.minecraft.util.*;
import net.minecraft.world.level.*;
import net.minecraft.world.level.biome.*;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.chunk.*;
import net.minecraft.world.level.chunk.status.WorldGenContext;
import net.minecraft.world.level.levelgen.*;
import net.minecraft.world.level.levelgen.placement.FeaturePlacer;

/**
 * The features of one chunk of the Nether alone, by vanilla's own classes, over a terrain
 * given to it: the vectors of `a_lone_chunk_of_the_nether_is_decorated_as_by_vanillas_classes`
 * in `crates/blazerod-game/src/generation/decorate/tests.rs`. With the server jar and its
 * libraries on the class path:
 *
 * <pre>java -cp ... LoneDecoration.java terrain_cx_cz.txt biome [terrain biome ...]</pre>
 *
 * A terrain is what the test writes when `BLAZEROD_TERRAIN_DIR` is set: the chunk, then
 * every block of the nine around it which is not air. A line is printed a terrain: the
 * chunk, the biome, how many blocks the features changed and a digest of them. Decorated
 * with its neighbours a chunk depends on their order, in vanilla as here; alone it does not.
 */
public class LoneDecoration {
    static final Map<Long, ProtoChunk> chunks = new HashMap<>();
    static final Map<BlockPos, BlockState> initial = new HashMap<>();
    static ServerLevel server;

    static boolean outside(BlockPos p) { return p.getY() < 0 || p.getY() >= 256; }

    static BlockState get(BlockPos p) {
        if (outside(p)) return net.minecraft.world.level.block.Blocks.VOID_AIR.defaultBlockState();
        var c = chunks.get(ChunkPos.pack(p.getX() >> 4, p.getZ() >> 4));
        return c == null ? net.minecraft.world.level.block.Blocks.AIR.defaultBlockState() : c.getBlockState(p);
    }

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

    public static void main(String[] args) throws Exception {
        var out = new PrintStream(new java.io.FileOutputStream(java.io.FileDescriptor.out), false, "UTF-8");
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        var repository = ServerPacksSource.createVanillaTrustedRepository();
        var packs = new WorldLoader.PackConfig(repository, WorldDataConfiguration.DEFAULT, false, true);
        var config = new WorldLoader.InitConfig(packs, Commands.CommandSelection.DEDICATED, PermissionSet.NO_PERMISSIONS);
        LayeredRegistryAccess<RegistryLayer> layers = Util.<LayeredRegistryAccess<RegistryLayer>>blockUntilDone(
            executor -> WorldLoader.load(config,
                context -> new WorldLoader.DataLoadOutput<>(Unit.INSTANCE, context.datapackDimensions()),
                (resources, managers, found, cookie) -> {
                    TagLoader.loadTagsForExistingRegistries(resources, RegistryLayer.createRegistryAccess().getLayer(RegistryLayer.STATIC))
                        .forEach(Registry.PendingTags::apply);
                    return found;
                },
                Util.backgroundExecutor(), executor)).get();
        RegistryAccess access = layers.compositeAccess();
        var settings = access.lookupOrThrow(Registries.NOISE_SETTINGS).getOrThrow(NoiseGeneratorSettings.NETHER);
        var preset = access.lookupOrThrow(Registries.MULTI_NOISE_BIOME_SOURCE_PARAMETER_LIST)
            .getOrThrow(MultiNoiseBiomeSourceParameterLists.NETHER);
        var source = MultiNoiseBiomeSource.createFromPreset(preset);
        var generator = new NoiseBasedChunkGenerator(source, settings);
        var context = new WorldGenContext(null, generator, null, null, null, null);
        var map = allocate(ChunkMap.class);
        set(ChunkMap.class, map, "worldGenContext", context);
        var cache = allocate(ServerChunkCache.class);
        set(ServerChunkCache.class, cache, "chunkMap", map);
        server = (ServerLevel) allocate(ServerLevel.class);
        set(ServerLevel.class, server, "chunkSource", cache);

        for (int n = 0; n + 1 < args.length; n += 2) {
            chunks.clear();
            initial.clear();
            decorate(Path.of(args[n]), args[n + 1], access, source, generator, out);
        }
        out.flush();
    }

    static void decorate(Path terrain, String name, RegistryAccess access, MultiNoiseBiomeSource source,
            NoiseBasedChunkGenerator generator, PrintStream out) throws Exception {
        var lines = Files.readAllLines(terrain);
        String[] head = lines.get(0).split(" ");
        int cx = Integer.parseInt(head[0]), cz = Integer.parseInt(head[1]);
        var height = LevelHeightAccessor.create(0, 256);
        var factory = PalettedContainerFactory.create(access);
        for (int x = cx - 1; x <= cx + 1; x++) {
            for (int z = cz - 1; z <= cz + 1; z++) {
                chunks.put(ChunkPos.pack(x, z), new ProtoChunk(new ChunkPos(x, z), UpgradeData.EMPTY, height, factory, null));
            }
        }
        for (int i = 1; i < lines.size(); i++) {
            String[] w = lines.get(i).split(" ");
            int x = Integer.parseInt(w[0]), y = Integer.parseInt(w[1]), z = Integer.parseInt(w[2]);
            BlockState state = Block.stateById(Integer.parseInt(w[3]));
            var chunk = chunks.get(ChunkPos.pack(x >> 4, z >> 4));
            chunk.getSection(chunk.getSectionIndex(y)).setBlockState(x & 15, y & 15, z & 15, state, false);
            initial.put(new BlockPos(x, y, z), state);
        }
        var biome = access.lookupOrThrow(Registries.BIOME).getOrThrow(
            net.minecraft.resources.ResourceKey.create(Registries.BIOME,
                net.minecraft.resources.Identifier.withDefaultNamespace(name)));

        InvocationHandler answer = (proxy, method, a) -> {
            switch (method.getName()) {
                case "getBlockState": return get((BlockPos) a[0]);
                case "getFluidState": return get((BlockPos) a[0]).getFluidState();
                case "isStateAtPosition": return ((Predicate<BlockState>) a[1]).test(get((BlockPos) a[0]));
                case "isFluidAtPosition": return ((Predicate<net.minecraft.world.level.material.FluidState>) a[1]).test(get((BlockPos) a[0]).getFluidState());
                case "setBlock": {
                    BlockPos p = (BlockPos) a[0];
                    var c = chunks.get(ChunkPos.pack(p.getX() >> 4, p.getZ() >> 4));
                    if (outside(p) || c == null) return false;
                    c.getSection(c.getSectionIndex(p.getY())).setBlockState(p.getX() & 15, p.getY() & 15, p.getZ() & 15, (BlockState) a[1], false);
                    return true;
                }
                case "destroyBlock": return true;
                case "getChunk": {
                    if (a.length >= 2 && a[0] instanceof Integer x) return chunks.get(ChunkPos.pack(x, (Integer) a[1]));
                    if (a.length == 1 && a[0] instanceof BlockPos p) return chunks.get(ChunkPos.pack(p.getX() >> 4, p.getZ() >> 4));
                    break;
                }
                case "getBlockEntity": return a.length == 1 ? null : Optional.empty();
                case "getRawBrightness": return 0;
                case "getBrightness": return 0;
                case "scheduleTick": return null;
                case "ensureCanWrite": return true;
                case "getBiome": return biome;
                case "getSeed": return 899L;
                case "getLevel": return server;
                case "registryAccess": return access;
                case "getMinY": return 0;
                case "getSeaLevel": return 32;
                case "getHeight": {
                    if (a == null || a.length == 0) return 256;
                    var type = (Heightmap.Types) a[0];
                    int x = (Integer) a[1], z = (Integer) a[2];
                    boolean wg = type.name().endsWith("_WG");
                    for (int y = 255; y >= 0; y--) {
                        var p = new BlockPos(x, y, z);
                        BlockState s = wg ? initial.getOrDefault(p, net.minecraft.world.level.block.Blocks.AIR.defaultBlockState()) : get(p);
                        if (type.isOpaque().test(s)) return y + 1;
                    }
                    return 0;
                }
            }
            if (method.isDefault()) return InvocationHandler.invokeDefault(proxy, method, a);
            throw new UnsupportedOperationException(method.toString());
        };
        var level = (WorldGenLevel) Proxy.newProxyInstance(LoneDecoration.class.getClassLoader(), new Class<?>[] {WorldGenLevel.class}, answer);

        var steps = FeatureSorter.buildFeaturesPerStep(List.copyOf(source.possibleBiomes()),
            b -> b.value().getGenerationSettings().features(), true);
        var origin = new BlockPos(cx * 16, 0, cz * 16);
        var random = new WorldgenRandom(new XoroshiroRandomSource(0L));
        long decoration = random.setDecorationSeed(899L, origin.getX(), origin.getZ());
        var placer = new FeaturePlacer(level, generator);
        var of = biome.value().getGenerationSettings().features();
        var before = shot(cx, cz);
        for (int step = 0; step < steps.size() && step < of.size(); step++) {
            var data = steps.get(step);
            var indices = new TreeSet<Integer>();
            for (var holder : of.get(step)) indices.add(data.indexMapping().applyAsInt(holder.value()));
            for (int index : indices) {
                random.setFeatureSeed(decoration, index, step);
                placer.placeWithBiomeCheck(data.features().get(index), random, origin);
            }
        }
        var after = shot(cx, cz);
        long digest = 0xcbf29ce484222325L;
        int changed = 0;
        for (int i = 0; i < after.length; i++) {
            if (after[i] == before[i]) continue;
            int x = cx * 16 - 16 + i / (48 * 256), z = cz * 16 - 16 + i / 256 % 48, y = i % 256;
            for (char c : (x + " " + y + " " + z + " " + after[i] + "\n").toCharArray()) {
                digest = (digest ^ c) * 0x100000001b3L;
            }
            changed++;
        }
        out.println(cx + " " + cz + " " + name + " " + changed + " " + String.format("%016x", digest));
    }

    static int[] shot(int cx, int cz) {
        int[] all = new int[48 * 48 * 256];
        int i = 0;
        var pos = new BlockPos.MutableBlockPos();
        for (int x = cx * 16 - 16; x < cx * 16 + 32; x++)
            for (int z = cz * 16 - 16; z < cz * 16 + 32; z++)
                for (int y = 0; y < 256; y++) all[i++] = Block.getId(get(pos.set(x, y, z)));
        return all;
    }
}
