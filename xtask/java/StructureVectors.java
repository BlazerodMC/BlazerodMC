import java.io.PrintStream;
import java.lang.reflect.Field;
import java.lang.reflect.InvocationHandler;
import java.lang.reflect.Method;
import java.lang.reflect.Proxy;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Comparator;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.Scanner;
import java.util.Set;
import java.util.TreeSet;
import java.util.function.Predicate;
import net.minecraft.SharedConstants;
import net.minecraft.commands.Commands;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.core.LayeredRegistryAccess;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.registries.Registries;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.RegistryLayer;
import net.minecraft.server.WorldLoader;
import net.minecraft.server.packs.repository.ServerPacksSource;
import net.minecraft.server.permissions.PermissionSet;
import net.minecraft.util.Unit;
import net.minecraft.util.Util;
import net.minecraft.world.level.LevelHeightAccessor;
import net.minecraft.world.level.WorldDataConfiguration;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.biome.Biomes;
import net.minecraft.world.level.biome.FixedBiomeSource;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.WorldGenLevel;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.EntityBlock;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.entity.RandomizableContainerBlockEntity;
import net.minecraft.world.level.block.entity.SpawnerBlockEntity;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.chunk.ProtoChunk;
import net.minecraft.world.level.levelgen.LegacyRandomSource;
import net.minecraft.world.level.levelgen.NoiseBasedChunkGenerator;
import net.minecraft.world.level.levelgen.NoiseGeneratorSettings;
import net.minecraft.world.level.levelgen.NoiseSettings;
import net.minecraft.world.level.levelgen.RandomState;
import net.minecraft.world.level.levelgen.WorldgenRandom;
import net.minecraft.world.level.levelgen.XoroshiroRandomSource;
import net.minecraft.world.level.levelgen.structure.BoundingBox;
import net.minecraft.world.level.levelgen.structure.BuiltinStructures;
import net.minecraft.world.level.levelgen.structure.SinglePieceStructure;
import net.minecraft.world.level.levelgen.structure.Structure;
import net.minecraft.world.level.levelgen.structure.StructurePiece;
import net.minecraft.world.level.levelgen.structure.pieces.StructurePiecesBuilder;
import net.minecraft.world.level.levelgen.structure.structures.JungleTemplePiece;
import net.minecraft.world.level.levelgen.structure.structures.NetherFortressStructure;
import net.minecraft.world.level.levelgen.structure.structures.StrongholdStructure;

/**
 * What vanilla's own classes lay and write of a structure, for the vectors of
 * `crates/blazerod-worldgen/tests`. The level is one of this program: a ground made of a
 * formula which the tests make too, on which `postProcess` of each piece is called chunk
 * after chunk. Run by hand with the server jar and its libraries on the class path:
 *
 * <pre>java -cp ... StructureVectors.java &lt;mode&gt; &lt; cases</pre>
 *
 * A case is `seed chunkX chunkZ`. The mode `temple-starts` says whether a jungle temple and
 * whether a desert pyramid would start there, by the heights of the ground alone. The mode `stronghold-layout` also takes the sea level and the
 * floor of the world, and prints a line a piece, as `fortress-layout` does. `stronghold`, `fortress` and `jungle_temple` print
 * what was written: blocks (`b`), fluid ticks (`t`), marks (`m`), containers with their
 * loot (`c`), spawners (`s`) and what the pieces save afterwards (`p`); `fortress` also
 * prints them as laid (`l`).
 */
public class StructureVectors {
    static final int MIN_Y = -64;
    static final int HEIGHT = 384;

    static boolean temple;
    static final Map<BlockPos, BlockState> written = new HashMap<>();
    static final Set<String> ticks = new TreeSet<>();
    static final Set<String> marks = new TreeSet<>();
    static final Map<BlockPos, BlockEntity> entities = new HashMap<>();
    static Object chunk;

    /** The height of the ground under the jungle temple. */
    static int ground(int x, int z) {
        return 70 + Math.floorMod((x >> 2) * 3 + (z >> 2) * 5, 9);
    }

    /** Air, water and stone, mixed; under an uneven floor for the temple. */
    static BlockState initial(int x, int y, int z) {
        if (temple) {
            if (y > ground(x, z)) return Blocks.AIR.defaultBlockState();
            if (y == ground(x, z)) return Blocks.STONE.defaultBlockState();
        }
        long h = (x * 73428767L) ^ (y * 9122713L) ^ (z * 42317861L);
        int v = (int) Math.floorMod(h ^ (h >>> 13), 8L);
        if (v < 3) return Blocks.AIR.defaultBlockState();
        return v == 3 ? Blocks.WATER.defaultBlockState() : Blocks.STONE.defaultBlockState();
    }

    static BlockState get(BlockPos pos) {
        BlockState state = written.get(pos);
        return state != null ? state : initial(pos.getX(), pos.getY(), pos.getZ());
    }

    static String at(BlockPos pos) {
        return pos.getX() + " " + pos.getY() + " " + pos.getZ();
    }

    /** A chunk which only takes the marks of post-processing. It is never constructed. */
    static class Marks extends ProtoChunk {
        private Marks() {
            super(null, null, null, null, null);
        }

        @Override
        public void markPosForPostProcessing(BlockPos pos) {
            marks.add(at(pos));
        }
    }

    static WorldGenLevel level() {
        InvocationHandler answer = (proxy, method, args) -> {
            switch (method.getName()) {
                case "getBlockState": return get((BlockPos) args[0]);
                case "getFluidState": return get((BlockPos) args[0]).getFluidState();
                case "setBlock": {
                    BlockPos pos = ((BlockPos) args[0]).immutable();
                    written.put(pos, (BlockState) args[1]);
                    entities.remove(pos);
                    // `WorldGenRegion.setBlock` marks what some blocks ask for, as soul
                    // sand does the block above it.
                    BlockPos mark = ((BlockState) args[1]).getPostProcessPos((WorldGenLevel) proxy, pos);
                    if (mark != null) marks.add(at(mark));
                    return true;
                }
                case "getBlockEntity": {
                    if (args.length != 1) break;
                    BlockPos pos = ((BlockPos) args[0]).immutable();
                    BlockState state = get(pos);
                    return entities.computeIfAbsent(pos, p -> state.getBlock() instanceof EntityBlock made ? made.newBlockEntity(p, state) : null);
                }
                case "scheduleTick": {
                    ticks.add(at((BlockPos) args[0]));
                    return null;
                }
                case "getChunk": return chunk;
                case "getMinY": return MIN_Y;
                case "getHeight":
                    if (args == null || args.length == 0) return HEIGHT;
                    // The first free block of a column.
                    if (args.length == 3) return ground((int) args[1], (int) args[2]) + 1;
                    break;
            }
            if (method.isDefault()) return InvocationHandler.invokeDefault(proxy, method, args);
            throw new UnsupportedOperationException(method.toString());
        };
        return (WorldGenLevel) Proxy.newProxyInstance(StructureVectors.class.getClassLoader(), new Class<?>[] {WorldGenLevel.class}, answer);
    }

    /** A record with what is given by name, everything else empty. */
    static Object make(Class<?> type, Object... given) throws Exception {
        var parts = type.getRecordComponents();
        Class<?>[] types = Arrays.stream(parts).map(p -> p.getType()).toArray(Class<?>[]::new);
        Object[] args = new Object[types.length];
        for (int i = 0; i < types.length; i++) {
            args[i] = types[i] == boolean.class ? (Object) false : types[i] == int.class ? (Object) 0 : types[i] == long.class ? (Object) 0L : null;
        }
        for (int i = 0; i < given.length; i += 2) {
            for (int j = 0; j < parts.length; j++) {
                if (parts[j].getName().equals(given[i])) args[j] = given[i + 1];
            }
        }
        var constructor = type.getDeclaredConstructor(types);
        constructor.setAccessible(true);
        return constructor.newInstance(args);
    }

    /** The pieces of a stronghold, by vanilla's own `generatePieces`. */
    static StructurePiecesBuilder stronghold(long seed, ChunkPos pos, int sea, int minY) throws Exception {
        Method generate = StrongholdStructure.class.getDeclaredMethod("generatePieces", StructurePiecesBuilder.class, Structure.GenerationContext.class);
        generate.setAccessible(true);
        var settings = (NoiseGeneratorSettings) make(NoiseGeneratorSettings.class, "noiseSettings", NoiseSettings.create(minY, HEIGHT), "seaLevel", sea);
        var generator = new NoiseBasedChunkGenerator(null, Holder.direct(settings));
        var context = (Structure.GenerationContext) make(Structure.GenerationContext.class,
            "chunkGenerator", generator, "random", new WorldgenRandom(new LegacyRandomSource(0L)),
            "seed", seed, "chunkPos", pos);
        var builder = new StructurePiecesBuilder();
        generate.invoke(null, builder, context);
        return builder;
    }

    /** The pieces of a nether fortress, by vanilla's own `generatePieces`, with the draws
     *  a structure start begins with. */
    static StructurePiecesBuilder fortress(long seed, ChunkPos pos) throws Exception {
        Method generate = NetherFortressStructure.class.getDeclaredMethod("generatePieces", StructurePiecesBuilder.class, Structure.GenerationContext.class);
        generate.setAccessible(true);
        var random = new WorldgenRandom(new LegacyRandomSource(0L));
        random.setLargeFeatureSeed(seed, pos.x(), pos.z());
        var context = (Structure.GenerationContext) make(Structure.GenerationContext.class,
            "random", random, "seed", seed, "chunkPos", pos);
        var builder = new StructurePiecesBuilder();
        generate.invoke(null, builder, context);
        return builder;
    }

    /** A piece as it is saved: its id, box, way and depth, then its own fields. */
    static String saved(StructurePiece piece) {
        CompoundTag tag = piece.createTag(null);
        BoundingBox b = piece.getBoundingBox();
        var line = new StringBuilder(tag.getStringOr("id", "").replace("minecraft:", ""));
        line.append(' ').append(b.minX()).append(' ').append(b.minY()).append(' ').append(b.minZ())
            .append(' ').append(b.maxX()).append(' ').append(b.maxY()).append(' ').append(b.maxZ())
            .append(' ').append(tag.getIntOr("O", -9)).append(' ').append(tag.getIntOr("GD", -9));
        var keys = new TreeSet<>(tag.keySet());
        keys.removeAll(List.of("id", "BB", "O", "GD"));
        for (String key : keys) line.append(' ').append(key).append('=').append(tag.get(key).toString().replace("\"", ""));
        return line.toString();
    }

    /** The registries of the vanilla datapack, as a server loads them. */
    static RegistryAccess registries() throws Exception {
        var repository = ServerPacksSource.createVanillaTrustedRepository();
        var packs = new WorldLoader.PackConfig(repository, WorldDataConfiguration.DEFAULT, false, true);
        var config = new WorldLoader.InitConfig(packs, Commands.CommandSelection.DEDICATED, PermissionSet.NO_PERMISSIONS);
        LayeredRegistryAccess<RegistryLayer> layers = Util.<LayeredRegistryAccess<RegistryLayer>>blockUntilDone(
            executor -> WorldLoader.load(
                config,
                context -> new WorldLoader.DataLoadOutput<>(Unit.INSTANCE, context.datapackDimensions()),
                (resources, managers, found, cookie) -> found,
                Util.backgroundExecutor(),
                executor)).get();
        return layers.compositeAccess();
    }

    /** Whether a temple of one piece would start in each chunk, its biome aside. */
    static void starts(Scanner in, PrintStream out) throws Exception {
        RegistryAccess access = registries();
        var settings = access.lookupOrThrow(Registries.NOISE_SETTINGS).getOrThrow(NoiseGeneratorSettings.OVERWORLD);
        // Any biome will do: the ground alone decides.
        var biome = access.lookupOrThrow(Registries.BIOME).getOrThrow(Biomes.JUNGLE);
        var generator = new NoiseBasedChunkGenerator(new FixedBiomeSource(biome), settings);
        Predicate<Holder<Biome>> any = found -> true;
        var height = LevelHeightAccessor.create(MIN_Y, HEIGHT);
        Method find = SinglePieceStructure.class.getDeclaredMethod("findGenerationPoint", Structure.GenerationContext.class);
        find.setAccessible(true);
        while (in.hasNextLong()) {
            long seed = in.nextLong();
            var pos = new ChunkPos(in.nextInt(), in.nextInt());
            var noises = RandomState.createForGenerator(access.lookupOrThrow(Registries.NOISE), seed, generator, height);
            var context = (Structure.GenerationContext) make(Structure.GenerationContext.class,
                "chunkGenerator", generator, "randomState", noises, "heightAccessor", height,
                "random", new WorldgenRandom(new LegacyRandomSource(0L)), "seed", seed, "chunkPos", pos,
                "biomeSource", generator.getBiomeSource(), "validBiome", any);
            var line = new StringBuilder("case " + seed + " " + pos.x() + " " + pos.z());
            for (var key : List.of(BuiltinStructures.JUNGLE_TEMPLE, BuiltinStructures.DESERT_PYRAMID)) {
                var structure = access.lookupOrThrow(Registries.STRUCTURE).getOrThrow(key).value();
                line.append(((Optional<?>) find.invoke(structure, context)).isPresent() ? " 1" : " 0");
            }
            out.println(line);
        }
    }

    public static void main(String[] args) throws Exception {
        var out = new PrintStream(new java.io.FileOutputStream(java.io.FileDescriptor.out), false, "UTF-8");
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        String mode = args[0];
        if (mode.equals("temple-starts")) {
            starts(new Scanner(System.in), out);
            out.flush();
            return;
        }
        temple = mode.equals("jungle_temple");
        Field unsafe = sun.misc.Unsafe.class.getDeclaredField("theUnsafe");
        unsafe.setAccessible(true);
        chunk = ((sun.misc.Unsafe) unsafe.get(null)).allocateInstance(Marks.class);
        WorldGenLevel level = level();
        var in = new Scanner(System.in);
        while (in.hasNextLong()) {
            long seed = in.nextLong();
            var start = new ChunkPos(in.nextInt(), in.nextInt());
            if (mode.equals("stronghold-layout")) {
                int sea = in.nextInt();
                int minY = in.nextInt();
                out.println("case " + seed + " " + start.x() + " " + start.z() + " " + sea + " " + minY);
                stronghold(seed, start, sea, minY).build().pieces().forEach(piece -> out.println(saved(piece)));
                continue;
            }
            if (mode.equals("fortress-layout")) {
                out.println("case " + seed + " " + start.x() + " " + start.z());
                fortress(seed, start).build().pieces().forEach(piece -> out.println(saved(piece)));
                continue;
            }
            written.clear();
            ticks.clear();
            marks.clear();
            entities.clear();
            List<StructurePiece> pieces;
            if (temple) {
                var random = new WorldgenRandom(new LegacyRandomSource(0L));
                random.setLargeFeatureSeed(seed, start.x(), start.z());
                pieces = List.of(new JungleTemplePiece(random, start.getMinBlockX(), start.getMinBlockZ()));
            } else if (mode.equals("fortress")) {
                pieces = fortress(seed, start).build().pieces();
            } else {
                pieces = stronghold(seed, start, 63, MIN_Y).build().pieces();
            }
            var laid = pieces.stream().map(StructureVectors::saved).map(line -> "l " + line).toList();
            BoundingBox all = BoundingBox.encapsulatingBoxes(pieces.stream().map(StructurePiece::getBoundingBox).toList()).orElseThrow();
            for (int x = all.minX() >> 4; x <= all.maxX() >> 4; x++) {
                for (int z = all.minZ() >> 4; z <= all.maxZ() >> 4; z++) {
                    if (Math.abs(x - start.x()) > 8 || Math.abs(z - start.z()) > 8) continue;
                    var random = new WorldgenRandom(new XoroshiroRandomSource(seed + x * 341873128712L + z * 132897987541L));
                    var box = new BoundingBox(x * 16, MIN_Y + 1, z * 16, x * 16 + 15, MIN_Y + HEIGHT - 1, z * 16 + 15);
                    for (var piece : pieces) {
                        if (piece.getBoundingBox().intersects(box)) {
                            piece.postProcess(level, null, null, random, box, new ChunkPos(x, z), BlockPos.ZERO);
                        }
                    }
                }
            }
            out.println("case " + seed + " " + start.x() + " " + start.z());
            if (mode.equals("fortress")) {
                // As laid, before `postProcess` takes what a piece had still to make.
                laid.forEach(out::println);
            }
            var sorted = new ArrayList<>(written.keySet());
            sorted.sort(Comparator.<BlockPos>comparingInt(p -> p.getY()).thenComparingInt(p -> p.getZ()).thenComparingInt(p -> p.getX()));
            for (BlockPos pos : sorted) {
                BlockState state = written.get(pos);
                if (state != initial(pos.getX(), pos.getY(), pos.getZ())) out.println("b " + at(pos) + " " + Block.getId(state));
            }
            ticks.forEach(t -> out.println("t " + t));
            marks.forEach(m -> out.println("m " + m));
            var held = new TreeSet<String>();
            for (var entity : entities.entrySet()) {
                if (entity.getValue() instanceof RandomizableContainerBlockEntity container) {
                    held.add("c " + at(entity.getKey()) + " " + container.getLootTable().identifier() + " " + container.getLootTableSeed());
                } else if (entity.getValue() instanceof SpawnerBlockEntity) {
                    held.add("s " + at(entity.getKey()));
                }
            }
            held.forEach(out::println);
            if (temple || mode.equals("fortress")) {
                pieces.forEach(piece -> out.println("p " + saved(piece)));
            }
        }
        out.flush();
    }
}
