import java.lang.reflect.Field;
import java.nio.file.*;
import java.util.*;
import java.util.function.Predicate;
import net.minecraft.SharedConstants;
import net.minecraft.core.*;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.resources.RegistryDataLoader;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.RegistryLayer;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.packs.PackType;
import net.minecraft.server.packs.repository.ServerPacksSource;
import net.minecraft.server.packs.resources.MultiPackResourceManager;
import net.minecraft.sounds.SoundEvent;
import net.minecraft.sounds.SoundSource;
import net.minecraft.tags.TagLoader;
import net.minecraft.util.RandomSource;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.Marker;
import net.minecraft.world.flag.FeatureFlagSet;
import net.minecraft.world.flag.FeatureFlags;
import net.minecraft.world.item.BlockItem;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.PlaceOnFluidBlockItem;
import net.minecraft.world.item.context.BlockPlaceContext;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.border.WorldBorder;
import net.minecraft.world.level.entity.EntityTypeTest;
import net.minecraft.world.level.gameevent.GameEvent;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.level.material.FluidState;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.BlockHitResult;
import net.minecraft.world.phys.Vec3;
import net.minecraft.world.phys.shapes.CollisionContext;
import net.minecraft.world.ticks.TickPriority;

/**
 * Writes what vanilla's {@code BlockItem.place} makes of every block item in each of the
 * situations below: {@code crates/blazerod-game/src/game/place/every_block.txt}. No server is
 * started. From an empty folder, where vanilla writes its logs, with the server and library jars
 * which {@code cargo xtask vanilla} left in {@code .ref} on the class path:
 *
 * <pre>java -cp &lt;jars&gt; &lt;checkout&gt;/xtask/java/Placements.java every_block.txt</pre>
 *
 * <p>Beside the file it lists, in {@code every_block.txt.asked}, what vanilla asked of this level
 * and did not get: the file must be empty.
 */
@SuppressWarnings("deprecation")
public class Placements {
    /** The cell aimed at: the one in front of the clicked face. */
    static final BlockPos AIMED = new BlockPos(2, -58, 0);

    record Case(String name, Direction face, float cursorY, float yaw, float pitch, Map<BlockPos, BlockState> blocks) {
        BlockPos clicked() {
            return AIMED.relative(face.getOpposite());
        }
    }

    static BlockState block(String name) {
        return BuiltInRegistries.BLOCK.getValue(net.minecraft.resources.Identifier.withDefaultNamespace(name))
                .defaultBlockState();
    }

    static List<Case> cases() {
        List<Case> cases = new ArrayList<>();
        BlockPos below = AIMED.below();
        String[] grounds = {
            "stone", "grass_block", "dirt", "farmland", "sand", "soul_sand", "soul_soil", "end_stone",
            "netherrack", "crimson_nylium", "mycelium", "clay", "snow_block", "moss_block", "hay_block",
        };
        float[] yaws = {0, 90, 180, -90};
        for (int i = 0; i < grounds.length; i++) {
            Map<BlockPos, BlockState> blocks = Map.of(below, block(grounds[i]));
            cases.add(new Case("on_" + grounds[i], Direction.UP, 1, yaws[i % 4], 40, blocks));
        }
        for (float yaw: yaws) {
            cases.add(new Case("floor_" + (int) yaw, Direction.UP, 1, yaw, 75, Map.of(below, block("stone"))));
            cases.add(new Case("ceiling_" + (int) yaw, Direction.DOWN, 0, yaw, -75,
                    Map.of(AIMED.above(), block("stone"))));
        }
        for (Direction face: List.of(Direction.NORTH, Direction.SOUTH, Direction.WEST, Direction.EAST)) {
            Map<BlockPos, BlockState> blocks = Map.of(AIMED.relative(face.getOpposite()), block("stone"));
            float yaw = face.getOpposite().toYRot();
            for (float height: new float[] {0.25F, 0.75F}) {
                cases.add(new Case("wall_" + face.getSerializedName() + (height < 0.5 ? "_low" : "_high"), face,
                        height, yaw, height < 0.5 ? 20 : -20, blocks));
            }
        }
        cases.add(new Case("trunk", Direction.NORTH, 0.5F, 0, 0, Map.of(AIMED.south(), block("jungle_log"))));
        cases.add(new Case("in_water", Direction.UP, 1, 0, 40,
                Map.of(below, block("dirt"), AIMED, block("water"))));
        cases.add(new Case("wall_in_water", Direction.NORTH, 0.5F, 0, 0,
                Map.of(AIMED.south(), block("stone"), AIMED, block("water"))));
        // Held from below and from above alike: which of the two a block takes shows.
        cases.add(new Case("between", Direction.UP, 1, 0, -40,
                Map.of(below, block("stone"), AIMED.above(), block("stone"))));
        // Onto one of its own: the clicked block takes one more, or turns what is put against it.
        for (String name: List.of("candle", "snow", "turtle_egg", "end_rod", "brown_mushroom_block", "jukebox",
                "campfire")) {
            cases.add(new Case("onto_" + name, Direction.UP, 1, 0, 40,
                    Map.of(below, block(name), below.below(), block("sand"))));
        }
        cases.add(new Case("beside_mushroom", Direction.NORTH, 0.5F, 0, 0,
                Map.of(AIMED.south(), block("brown_mushroom_block"))));
        cases.add(new Case("by_water", Direction.UP, 1, 0, 40,
                Map.of(below, block("sand"), below.east(), block("water"))));
        return cases;
    }

    /** A level which holds the given blocks, air elsewhere: allocated, never constructed. */
    static final class World extends ServerLevel {
        Map<BlockPos, BlockState> blocks;
        Map<BlockPos, BlockState> written;
        RegistryAccess access;

        private World() {
            super(null, null, null, null, null, null, null, false);
        }

        @Override
        public BlockState getBlockState(BlockPos pos) {
            BlockState state = written.get(pos);
            if (state == null) {
                state = blocks.get(pos);
            }
            return state == null ? block("air") : state;
        }

        @Override
        public FluidState getFluidState(BlockPos pos) {
            return getBlockState(pos).getFluidState();
        }

        @Override
        public boolean setBlock(BlockPos pos, BlockState state, int flags, int limit) {
            written.put(pos.immutable(), state);
            return true;
        }

        @Override
        public BlockEntity getBlockEntity(BlockPos pos) {
            return null;
        }

        @Override
        public int getMinY() {
            return -64;
        }

        @Override
        public int getHeight() {
            return 384;
        }

        @Override
        public int getRawBrightness(BlockPos pos, int darkening) {
            return 15;
        }

        @Override
        public boolean isUnobstructed(BlockState state, BlockPos pos, CollisionContext context) {
            return true;
        }

        @Override
        public WorldBorder getWorldBorder() {
            return new WorldBorder();
        }

        @Override
        public FeatureFlagSet enabledFeatures() {
            return FeatureFlags.DEFAULT_FLAGS;
        }

        @Override
        public RegistryAccess registryAccess() {
            return access;
        }

        @Override
        public RandomSource getRandom() {
            return RandomSource.create(0);
        }

        @Override
        public void scheduleTick(BlockPos pos, Block type, int delay, TickPriority priority) {}

        @Override
        public void scheduleTick(BlockPos pos, Block type, int delay) {}

        @Override
        public void scheduleTick(BlockPos pos, Fluid type, int delay, TickPriority priority) {}

        @Override
        public void scheduleTick(BlockPos pos, Fluid type, int delay) {}

        @Override
        public List<Entity> getEntities(Entity except, AABB box, Predicate<? super Entity> selector) {
            return List.of();
        }

        @Override
        public <T extends Entity> List<T> getEntities(EntityTypeTest<Entity, T> type, AABB box,
                Predicate<? super T> selector) {
            return List.of();
        }

        @Override
        public void blockEvent(BlockPos pos, Block block, int type, int data) {}

        @Override
        public void updateNeighborsAt(BlockPos pos, Block block) {}

        @Override
        public void neighborShapeChanged(Direction direction, BlockPos pos, BlockPos from, BlockState state,
                int flags, int limit) {}

        @Override
        public void playSeededSound(Entity except, double x, double y, double z, Holder<SoundEvent> sound,
                SoundSource source, float volume, float pitch, long seed) {}

        @Override
        public void gameEvent(Holder<GameEvent> event, Vec3 position, GameEvent.Context context) {}
    }

    /** The context of a click by somebody who looks this way. */
    static final class Click extends BlockPlaceContext {
        final Entity eyes;

        Click(World world, ItemStack stack, Case at, Entity eyes) {
            super(world, null, InteractionHand.MAIN_HAND, stack, hit(at));
            this.eyes = eyes;
        }

        static BlockHitResult hit(Case at) {
            BlockPos clicked = at.clicked();
            Direction face = at.face();
            double x = face.getAxis() == Direction.Axis.X ? (face.getStepX() + 1) / 2 : 0.5;
            double y = face.getAxis() == Direction.Axis.Y ? (face.getStepY() + 1) / 2 : at.cursorY();
            double z = face.getAxis() == Direction.Axis.Z ? (face.getStepZ() + 1) / 2 : 0.5;
            Vec3 point = new Vec3(clicked.getX() + x, clicked.getY() + y, clicked.getZ() + z);
            return new BlockHitResult(point, face, clicked, false);
        }

        @Override
        public Direction getNearestLookingDirection() {
            return Direction.orderedByNearest(eyes)[0];
        }

        @Override
        public Direction getNearestLookingVerticalDirection() {
            return Direction.getFacingAxis(eyes, Direction.Axis.Y);
        }

        @Override
        public Direction[] getNearestLookingDirections() {
            Direction[] directions = Direction.orderedByNearest(eyes);
            if (replacingClickedOnBlock()) {
                return directions;
            }
            List<Direction> order = new ArrayList<>(Arrays.asList(directions));
            Direction behind = getClickedFace().getOpposite();
            order.remove(behind);
            order.add(0, behind);
            return order.toArray(Direction[]::new);
        }

        @Override
        public Direction getHorizontalDirection() {
            return Direction.fromYRot(eyes.getYRot());
        }

        @Override
        public float getRotation() {
            return eyes.getYRot();
        }
    }

    static Object allocate(Class<?> type) throws Exception {
        Field field = Class.forName("sun.misc.Unsafe").getDeclaredField("theUnsafe");
        field.setAccessible(true);
        return ((sun.misc.Unsafe) field.get(null)).allocateInstance(type);
    }

    /** Tags, and the components of the items, which a server binds when it loads its datapacks. */
    static RegistryAccess load() {
        var pack = ServerPacksSource.createVanillaPackSource().fullResources();
        var resources = new MultiPackResourceManager(PackType.SERVER_DATA, List.of(pack));
        var builtIn = RegistryAccess.fromRegistryOfRegistries(BuiltInRegistries.REGISTRY);
        TagLoader.loadTagsForExistingRegistries(resources, builtIn).forEach(Registry.PendingTags::apply);
        var layers = RegistryLayer.createRegistryAccess();
        var context = layers.getAccessForLoading(RegistryLayer.WORLD).listRegistries().toList();
        var world = RegistryDataLoader.load(resources, context, RegistryDataLoader.WORLD_REGISTRIES, Runnable::run)
                .join();
        RegistryAccess access = layers.replaceFrom(RegistryLayer.WORLD, world).compositeAccess();
        BuiltInRegistries.DATA_COMPONENT_INITIALIZERS.build(access).forEach(pending -> pending.apply());
        return access;
    }

    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        RegistryAccess access = load();
        World world = (World) allocate(World.class);
        world.access = access;
        Field seeds = net.minecraft.world.level.Level.class.getDeclaredField("soundSeedGenerator");
        seeds.setAccessible(true);
        seeds.set(world, RandomSource.create(0));
        Marker eyes = (Marker) allocate(Marker.class);
        List<Case> cases = cases();
        List<String> lines = new ArrayList<>();
        lines.add("# What vanilla 26.4.1 makes of a block item: see xtask/java/Placements.java.");
        lines.add("# @ case face cursorY yaw pitch blocks(x,y,z,state); the aimed cell is "
                + AIMED.getX() + "," + AIMED.getY() + "," + AIMED.getZ() + ".");
        lines.add("# item answer...: `-` nothing, a state for the aimed cell alone, else dx,dy,dz,state+...,");
        lines.add("# `?` vanilla asked for more than this level has.");
        for (Case at: cases) {
            StringJoiner blocks = new StringJoiner(";");
            at.blocks().entrySet().stream().sorted(Map.Entry.comparingByKey())
                    .forEach(entry -> blocks.add(entry.getKey().getX() + "," + entry.getKey().getY() + ","
                            + entry.getKey().getZ() + "," + Block.getId(entry.getValue())));
            lines.add("@ " + at.name() + " " + at.face().get3DDataValue() + " " + at.cursorY() + " " + at.yaw() + " "
                    + at.pitch() + " " + blocks);
        }
        Map<String, Integer> failures = new TreeMap<>();
        for (Item item: BuiltInRegistries.ITEM) {
            if (!(item instanceof BlockItem blockItem)) {
                continue;
            }
            StringJoiner line = new StringJoiner(" ");
            line.add(BuiltInRegistries.ITEM.getKey(item).getPath());
            for (Case at: cases) {
                world.blocks = at.blocks();
                world.written = new HashMap<>();
                eyes.setYRot(at.yaw());
                eyes.setXRot(at.pitch());
                try {
                    // Placed by looking at a fluid, a click on a block does nothing.
                    if (!(item instanceof PlaceOnFluidBlockItem)) {
                        blockItem.place(new Click(world, new ItemStack(item, 3), at, eyes));
                    }
                    line.add(answer(world));
                } catch (RuntimeException e) {
                    failures.merge(e.toString() + " " + Arrays.toString(e.getStackTrace()).split(",")[0], 1,
                            Integer::sum);
                    line.add("?");
                }
            }
            lines.add(line.toString());
        }
        Files.write(Path.of(args[0]), lines);
        // Bootstrap turns the standard output into log lines: a file of its own.
        Files.write(Path.of(args[0] + ".asked"),
                failures.entrySet().stream().map(failure -> failure.getValue() + " times: " + failure.getKey()).toList());
    }

    static String answer(World world) {
        List<Map.Entry<BlockPos, BlockState>> changed = world.written.entrySet().stream()
                .filter(entry -> entry.getValue() != world.blocks.getOrDefault(entry.getKey(), block("air")))
                .sorted(Map.Entry.comparingByKey())
                .toList();
        if (changed.isEmpty()) {
            return "-";
        }
        if (changed.size() == 1 && changed.get(0).getKey().equals(AIMED)) {
            return Integer.toString(Block.getId(changed.get(0).getValue()));
        }
        StringJoiner all = new StringJoiner("+");
        for (var entry: changed) {
            BlockPos at = entry.getKey().subtract(AIMED);
            all.add(at.getX() + "," + at.getY() + "," + at.getZ() + "," + Block.getId(entry.getValue()));
        }
        return all.toString();
    }
}
