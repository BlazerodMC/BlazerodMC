import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.file.*;
import java.util.*;
import net.minecraft.SharedConstants;
import net.minecraft.core.BlockPos;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.resources.Identifier;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.BaseRailBlock;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.PoweredRailBlock;
import net.minecraft.world.level.block.RailState;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.block.state.properties.BlockStateProperties;
import net.minecraft.world.level.block.state.properties.Property;
import net.minecraft.world.level.block.state.properties.RailShape;

/**
 * Writes how vanilla shapes and powers rails in worlds drawn at random:
 * {@code crates/blazerod-game/src/block/rail/vectors.txt}. No server is started, and no update
 * runs: only what {@code RailState.place} and {@code PoweredRailBlock.updateState} write
 * themselves. From an empty folder, with the jars which {@code cargo xtask vanilla} left in
 * {@code .ref} on the class path:
 *
 * <pre>java -cp &lt;jars&gt; &lt;checkout&gt;/xtask/java/Rails.java vectors.txt</pre>
 */
public class Rails {
    static final BlockPos CENTRE = new BlockPos(8, -58, 8);

    /** A level which holds the given blocks, air elsewhere: allocated, never constructed. */
    static final class World extends ServerLevel {
        Map<BlockPos, BlockState> blocks;

        private World() {
            super(null, null, null, null, null, null, null, false);
        }

        @Override
        public BlockState getBlockState(BlockPos pos) {
            BlockState state = blocks.get(pos);
            return state == null ? block("air") : state;
        }

        @Override
        public boolean setBlock(BlockPos pos, BlockState state, int flags, int limit) {
            blocks.put(pos.immutable(), state);
            return true;
        }

        @Override
        public void updateNeighborsAt(BlockPos pos, Block block) {}
    }

    static BlockState block(String name) {
        return BuiltInRegistries.BLOCK.getValue(Identifier.withDefaultNamespace(name)).defaultBlockState();
    }

    static <T extends Comparable<T>> BlockState any(BlockState state, Property<T> property, Random random) {
        List<T> values = List.copyOf(property.getPossibleValues());
        return state.setValue(property, values.get(random.nextInt(values.size())));
    }

    static BlockState rail(String name, Random random) {
        BlockState state = block(name);
        state = any(state, ((BaseRailBlock) state.getBlock()).getShapeProperty(), random);
        return state.hasProperty(BlockStateProperties.POWERED)
                ? any(state, BlockStateProperties.POWERED, random)
                : state;
    }

    /** Rails all around the centre, at three heights, and sometimes a source of power. */
    static Map<BlockPos, BlockState> junction(Random random) {
        String[] kinds = {"rail", "rail", "rail", "powered_rail", "detector_rail", "activator_rail"};
        Map<BlockPos, BlockState> blocks = new LinkedHashMap<>();
        int density = 2 + random.nextInt(5);
        for (BlockPos pos: BlockPos.betweenClosed(CENTRE.offset(-2, -1, -2), CENTRE.offset(2, 1, 2))) {
            boolean near = Math.abs(pos.getX() - CENTRE.getX()) + Math.abs(pos.getZ() - CENTRE.getZ()) <= 2;
            if (near && random.nextInt(8) < density) {
                blocks.put(pos.immutable(), rail(kinds[random.nextInt(kinds.length)], random));
            }
        }
        blocks.put(CENTRE, rail(kinds[random.nextInt(kinds.length)], random));
        if (random.nextBoolean()) {
            blocks.put(CENTRE.below(), block("redstone_block"));
        }
        return blocks;
    }

    /** A line of powered rails which climbs and falls, with its faults, and one source. */
    static Map<BlockPos, BlockState> line(Random random) {
        boolean alongX = random.nextBoolean();
        int from = -random.nextInt(11);
        int to = random.nextInt(11);
        int[] heights = new int[to - from + 1];
        for (int i = 1; i < heights.length; i++) {
            int step = random.nextInt(8);
            heights[i] = heights[i - 1] + (step == 0 ? 1 : step == 1 ? -1 : 0);
        }
        Map<BlockPos, BlockState> blocks = new LinkedHashMap<>();
        List<BlockPos> rails = new ArrayList<>();
        for (int at = from; at <= to; at++) {
            int i = at - from;
            int y = heights[i] - heights[-from];
            BlockPos pos = CENTRE.offset(alongX ? at : 0, y, alongX ? 0 : at);
            boolean upBack = i > 0 && heights[i - 1] > heights[i];
            boolean upOn = i + 1 < heights.length && heights[i + 1] > heights[i];
            RailShape shape = alongX
                    ? upBack ? RailShape.ASCENDING_WEST : upOn ? RailShape.ASCENDING_EAST : RailShape.EAST_WEST
                    : upBack ? RailShape.ASCENDING_NORTH : upOn ? RailShape.ASCENDING_SOUTH : RailShape.NORTH_SOUTH;
            BlockState state = block("powered_rail")
                    .setValue(BlockStateProperties.RAIL_SHAPE_STRAIGHT, shape)
                    .setValue(BlockStateProperties.POWERED, random.nextInt(20) != 0);
            if (at != 0) {
                int fault = random.nextInt(60);
                if (fault == 0) {
                    continue;
                } else if (fault == 1) {
                    state = block("activator_rail")
                            .setValue(BlockStateProperties.RAIL_SHAPE_STRAIGHT, shape)
                            .setValue(BlockStateProperties.POWERED, true);
                } else if (fault == 2) {
                    state = state.setValue(BlockStateProperties.RAIL_SHAPE_STRAIGHT,
                            alongX ? RailShape.NORTH_SOUTH : RailShape.EAST_WEST);
                }
            }
            blocks.put(pos, state);
            rails.add(pos);
        }
        if (random.nextInt(8) != 0) {
            // Under an end of the line as often as anywhere.
            int chosen = random.nextInt(3) == 0 ? (random.nextBoolean() ? 0 : rails.size() - 1)
                    : random.nextInt(rails.size());
            blocks.put(rails.get(chosen).below(), block("redstone_block"));
        }
        return blocks;
    }

    static String written(Map<BlockPos, BlockState> blocks, Map<BlockPos, BlockState> before) {
        StringJoiner all = new StringJoiner(";");
        blocks.forEach((pos, state) -> {
            if (before == null || before.get(pos) != state) {
                all.add((pos.getX() - CENTRE.getX()) + "," + (pos.getY() - CENTRE.getY()) + ","
                        + (pos.getZ() - CENTRE.getZ()) + "," + Block.getId(state));
            }
        });
        return all.length() == 0 ? "-" : all.toString();
    }

    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        var access = net.minecraft.core.RegistryAccess.fromRegistryOfRegistries(BuiltInRegistries.REGISTRY);
        var pack = net.minecraft.server.packs.repository.ServerPacksSource.createVanillaPackSource().fullResources();
        var resources = new net.minecraft.server.packs.resources.MultiPackResourceManager(
                net.minecraft.server.packs.PackType.SERVER_DATA, List.of(pack));
        // Which blocks are rails is said by a tag.
        net.minecraft.tags.TagLoader.loadTagsForExistingRegistries(resources, access)
                .forEach(net.minecraft.core.Registry.PendingTags::apply);
        Field unsafe = Class.forName("sun.misc.Unsafe").getDeclaredField("theUnsafe");
        unsafe.setAccessible(true);
        World world = (World) ((sun.misc.Unsafe) unsafe.get(null)).allocateInstance(World.class);
        Method power = PoweredRailBlock.class.getDeclaredMethod("updateState", BlockState.class, Level.class,
                BlockPos.class, Block.class);
        power.setAccessible(true);
        List<String> lines = new ArrayList<>();
        lines.add("# How vanilla 26.4.1 shapes and powers rails: see xtask/java/Rails.java.");
        lines.add("# `place` or `power` of the rail at 0,0,0 | the blocks, x,y,z,state;... | those it writes.");
        Random random = new Random(1);
        for (int i = 0; i < 1000; i++) {
            boolean placing = i < 600;
            Map<BlockPos, BlockState> blocks = placing ? junction(random) : line(random);
            world.blocks = new LinkedHashMap<>(blocks);
            BlockState state = blocks.get(CENTRE);
            if (placing) {
                RailShape shape = state.getValue(((BaseRailBlock) state.getBlock()).getShapeProperty());
                new RailState(world, CENTRE, state).place(world.hasNeighborSignal(CENTRE), true, shape);
            } else {
                power.invoke(state.getBlock(), state, world, CENTRE, state.getBlock());
            }
            lines.add((placing ? "place" : "power") + "|" + written(blocks, null) + "|"
                    + written(world.blocks, blocks));
        }
        Files.write(Path.of(args[0]), lines);
    }
}
