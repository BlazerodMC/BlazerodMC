import java.io.Reader;
import java.lang.reflect.Field;
import java.nio.file.*;
import java.util.*;
import com.google.gson.JsonParser;
import com.mojang.serialization.JsonOps;
import net.minecraft.SharedConstants;
import net.minecraft.core.*;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.nbt.NbtOps;
import net.minecraft.nbt.TagParser;
import net.minecraft.resources.RegistryDataLoader;
import net.minecraft.resources.RegistryOps;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.RegistryLayer;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.packs.PackType;
import net.minecraft.server.packs.repository.ServerPacksSource;
import net.minecraft.server.packs.resources.MultiPackResourceManager;
import net.minecraft.tags.TagLoader;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.crafting.CraftingInput;
import net.minecraft.world.item.crafting.CraftingRecipe;
import net.minecraft.world.item.crafting.Recipe;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.saveddata.maps.MapId;
import net.minecraft.world.level.saveddata.maps.MapItemSavedData;

/**
 * Writes what vanilla's crafting table makes of many grids of stacks which the special recipes
 * read: {@code crates/blazerod-game/src/crafting/special.txt}. No server is started. From an empty
 * folder, with the server and library jars which {@code cargo xtask vanilla} left in {@code .ref}
 * on the class path:
 *
 * <pre>java -cp &lt;jars&gt; &lt;checkout&gt;/xtask/java/SpecialRecipes.java special.txt
 *     &lt;.ref&gt;/generated/data/minecraft/recipe</pre>
 *
 * <p>A line {@code s <stack>} adds a stack, in SNBT, to a list; a line
 * {@code g <width> <cells> <recipe> <result> <left>} is a grid: its cells are indexes in that
 * list ({@code -} for an empty one), and so are the result and what each cell leaves behind.
 * The maps 0 to 3 have the scales 0, 3, 4 and 2; the others are not known.
 */
public class SpecialRecipes {
    static final int[] SCALES = {0, 3, 4, 2};
    static RegistryAccess access;
    static RegistryOps<net.minecraft.nbt.Tag> ops;
    static final Map<String, Integer> INDEX = new HashMap<>();
    static final List<String> LINES = new ArrayList<>();

    static final class World extends ServerLevel {
        private World() {
            super(null, null, null, null, null, null, null, false);
        }

        @Override
        public MapItemSavedData getMapData(MapId id) {
            return id.id() < 0 || id.id() >= SCALES.length ? null
                    : MapItemSavedData.createFresh(0, 0, (byte) SCALES[id.id()], false, false, Level.OVERWORLD);
        }
    }

    static World world;
    static Map<String, CraftingRecipe> recipes;
    static final Set<String> SEEN = new HashSet<>();
    static final List<String> GRIDS = new ArrayList<>();
    /** How many grids each recipe has, so that none fills the file. */
    static final Map<String, Integer> COUNTS = new HashMap<>();

    static int index(ItemStack stack) {
        String text = ItemStack.CODEC.encodeStart(ops, stack).getOrThrow().toString();
        Integer found = INDEX.get(text);
        if (found == null) {
            found = INDEX.size();
            INDEX.put(text, found);
            LINES.add("s " + text);
        }
        return found;
    }

    static ItemStack stack(String snbt) {
        try {
            var tag = TagParser.parseCompoundFully(snbt);
            return ItemStack.CODEC.parse(ops, tag).getOrThrow();
        } catch (Exception e) {
            throw new IllegalStateException(snbt, e);
        }
    }

    static List<ItemStack> pool(String... entries) {
        List<ItemStack> stacks = new ArrayList<>();
        for (String entry: entries) {
            int bracket = entry.indexOf('{');
            String id = bracket < 0 ? entry : entry.substring(0, bracket);
            String components = bracket < 0 ? "" : ",components:" + entry.substring(bracket);
            stacks.add(stack("{id:\"minecraft:" + id + "\"" + components + "}"));
        }
        return stacks;
    }

    static String book(int generation) {
        return "written_book{\"minecraft:written_book_content\":{title:\"T" + generation
                + "\",author:\"A\",generation:" + generation + ",pages:[\"p\"]}}";
    }

    static String patterns(String id, int count) {
        StringJoiner layers = new StringJoiner(",", "[", "]");
        for (int i = 0; i < count; i++) {
            layers.add("{pattern:\"minecraft:" + (i % 2 == 0 ? "creeper" : "border") + "\",color:\"blue\"}");
        }
        return id + "{\"minecraft:banner_patterns\":" + layers + "}";
    }

    static List<List<ItemStack>> themes() {
        String enchanted = "\"minecraft:enchantments\":{\"minecraft:vanishing_curse\":1,\"minecraft:unbreaking\":3}";
        return List.of(
                pool("wooden_pickaxe", "wooden_pickaxe{\"minecraft:damage\":1}", "wooden_pickaxe{\"minecraft:damage\":58}",
                        "wooden_pickaxe{\"minecraft:damage\":30," + enchanted + "}",
                        "wooden_pickaxe{\"minecraft:damage\":40,\"minecraft:enchantments\":{\"minecraft:binding_curse\":1},\"minecraft:custom_name\":\"n\"}",
                        "wooden_pickaxe{\"minecraft:damage\":50,\"minecraft:max_damage\":200}",
                        "wooden_pickaxe{\"!minecraft:damage\":{}}", "wooden_pickaxe{\"minecraft:unbreakable\":{}}",
                        "iron_pickaxe{\"minecraft:damage\":100}", "elytra{\"minecraft:damage\":400}",
                        "elytra{\"minecraft:damage\":431," + enchanted + "}", "enchanted_book", "stick"),
                pool("leather_boots", "leather_boots{\"minecraft:dyed_color\":16711680}",
                        "leather_boots{\"minecraft:dyed_color\":255,\"minecraft:damage\":3," + enchanted + "}",
                        "leather_boots{\"minecraft:dyed_color\":0}", "leather_helmet{\"minecraft:custom_name\":\"n\"}",
                        "wolf_armor", "leather_horse_armor{\"minecraft:dyed_color\":-1}", "red_dye", "blue_dye",
                        "white_dye", "black_dye", "yellow_dye", "red_dye{\"minecraft:dye\":\"lime\"}",
                        "green_dye{\"!minecraft:dye\":{}}", "stick{\"minecraft:dye\":\"red\"}", "iron_boots"),
                pool(book(0), book(1), book(2), "written_book", "writable_book", "writable_book", "writable_book",
                        "book", "stick"),
                pool("white_banner", "white_banner", patterns("white_banner", 1), patterns("white_banner", 6),
                        patterns("white_banner", 7), "red_banner", patterns("red_banner", 2),
                        "white_banner{\"minecraft:custom_name\":\"n\"}", "shield", "shield",
                        "shield{\"minecraft:damage\":5,\"minecraft:custom_name\":\"s\"}", patterns("shield", 1),
                        "shield{\"minecraft:base_color\":\"red\"}"),
                pool("brick", "brick", "brick{\"minecraft:custom_name\":\"b\"}", "angler_pottery_sherd",
                        "skull_pottery_sherd", "heart_pottery_sherd", "stick", "water_bucket"),
                pool("filled_map{\"minecraft:map_id\":0}", "filled_map{\"minecraft:map_id\":1}",
                        "filled_map{\"minecraft:map_id\":2}", "filled_map{\"minecraft:map_id\":3,\"minecraft:custom_name\":\"m\"}",
                        "filled_map{\"minecraft:map_id\":9}", "filled_map", "map", "paper", "stick"));
    }

    static void fireworks(Random random) {
        List<ItemStack> pool = pool("gunpowder", "gunpowder", "gunpowder", "paper", "paper", "red_dye", "blue_dye",
                "white_dye{\"minecraft:dye\":\"lime\"}", "green_dye{\"!minecraft:dye\":{}}", "stick{\"minecraft:dye\":\"red\"}",
                "diamond", "glowstone_dust", "feather", "fire_charge", "gold_nugget", "creeper_head", "skeleton_skull",
                "stick", "firework_star", "firework_star{\"minecraft:firework_explosion\":{shape:\"creeper\"}}",
                "firework_star{\"minecraft:firework_explosion\":{shape:\"star\",colors:[1,2],fade_colors:[3],has_trail:true},"
                        + "\"minecraft:custom_name\":\"s\"}",
                "firework_rocket");
        for (int tries = 0; tries < 100_000; tries++) {
            int width = random.nextBoolean() ? 3 : 2;
            ItemStack[] cells = new ItemStack[width * width];
            Arrays.fill(cells, ItemStack.EMPTY);
            int filled = 2 + random.nextInt(random.nextInt(4) == 0 ? cells.length - 1 : 3);
            // What each of the three recipes starts from, then anything.
            int kind = random.nextInt(3);
            int[][] bases = {{0, 3}, {0, 5}, {19, 6}};
            for (int i = 0; i < filled; i++) {
                int drawn = i < 2 && random.nextInt(8) != 0 ? bases[kind][i] : random.nextInt(pool.size());
                int at = random.nextInt(cells.length);
                while (!cells[at].isEmpty()) {
                    at = random.nextInt(cells.length);
                }
                cells[at] = pool.get(drawn);
            }
            add(cells, width, 900);
        }
    }

    /** Lists what vanilla makes of `cells`, unless its recipe already has its share. */
    static void add(ItemStack[] cells, int width, int nothing) {
            List<ItemStack> list = Arrays.asList(cells);
            if (list.stream().allMatch(ItemStack::isEmpty)) {
                return;
            }
            var placed = CraftingInput.ofPositioned(width, width, list);
            CraftingInput input = placed.input();
            String name = "-";
            ItemStack result = ItemStack.EMPTY;
            List<ItemStack> left = List.of();
            for (var entry: recipes.entrySet()) {
                if (entry.getValue().matches(input, world)) {
                    name = entry.getKey().replace(".json", "");
                    result = entry.getValue().assemble(input);
                    left = entry.getValue().getRemainingItems(input);
                    break;
                }
            }
            if (COUNTS.getOrDefault(name, 0) >= (name.equals("-") ? nothing : 90)) {
                return;
            }
            StringJoiner inside = new StringJoiner(",");
            for (ItemStack cell: cells) {
                inside.add(cell.isEmpty() ? "-" : Integer.toString(index(cell)));
            }
            if (!SEEN.add(width + " " + inside)) {
                return;
            }
            COUNTS.merge(name, 1, Integer::sum);
            StringJoiner leaves = new StringJoiner(",");
            for (int y = 0; y < width; y++) {
                for (int x = 0; x < width; x++) {
                    int column = x - placed.left();
                    int row = y - placed.top();
                    boolean within = !left.isEmpty() && column >= 0 && column < input.width() && row >= 0
                            && row < input.height();
                    ItemStack after = within ? left.get(column + row * input.width()) : ItemStack.EMPTY;
                    leaves.add(after.isEmpty() ? "-" : Integer.toString(index(after)));
                }
            }
            GRIDS.add("g " + width + " " + inside + " " + name + " "
                    + (result.isEmpty() ? "-" : Integer.toString(index(result))) + " " + leaves);
    }

    static RegistryAccess load() {
        var pack = ServerPacksSource.createVanillaPackSource().fullResources();
        var resources = new MultiPackResourceManager(PackType.SERVER_DATA, List.of(pack));
        var builtIn = RegistryAccess.fromRegistryOfRegistries(BuiltInRegistries.REGISTRY);
        TagLoader.loadTagsForExistingRegistries(resources, builtIn).forEach(Registry.PendingTags::apply);
        var layers = RegistryLayer.createRegistryAccess();
        var context = layers.getAccessForLoading(RegistryLayer.WORLD).listRegistries().toList();
        var world = RegistryDataLoader.load(resources, context, RegistryDataLoader.WORLD_REGISTRIES, Runnable::run)
                .join();
        RegistryAccess loaded = layers.replaceFrom(RegistryLayer.WORLD, world).compositeAccess();
        BuiltInRegistries.DATA_COMPONENT_INITIALIZERS.build(loaded).forEach(pending -> pending.apply());
        return loaded;
    }

    /** The crafting recipes of the datapack, in the order vanilla tries them: by name. */
    static Map<String, CraftingRecipe> recipes(Path folder) throws Exception {
        var json = RegistryOps.create(JsonOps.INSTANCE, access);
        Map<String, CraftingRecipe> found = new TreeMap<>();
        try (var files = Files.list(folder)) {
            for (Path file: files.filter(path -> path.toString().endsWith(".json")).toList()) {
                try (Reader reader = Files.newBufferedReader(file)) {
                    var recipe = Recipe.CODEC.parse(json, JsonParser.parseReader(reader)).getOrThrow().value();
                    if (recipe instanceof CraftingRecipe crafting) {
                        // The order of the files, whose name ends in `.json`.
                        found.put(file.getFileName().toString(), crafting);
                    }
                }
            }
        }
        return found;
    }

    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        access = load();
        ops = RegistryOps.create(NbtOps.INSTANCE, access);
        Field unsafe = Class.forName("sun.misc.Unsafe").getDeclaredField("theUnsafe");
        unsafe.setAccessible(true);
        world = (World) ((sun.misc.Unsafe) unsafe.get(null)).allocateInstance(World.class);
        recipes = recipes(Path.of(args[1]));
        if (recipes.size() < 1000) {
            throw new IllegalStateException(recipes.size() + " recipes");
        }
        var themes = themes();
        Random random = new Random(103);
        for (int tries = 0; tries < 400_000; tries++) {
            int theme = random.nextInt(themes.size());
            List<ItemStack> pool = themes.get(theme);
            int width = theme >= 4 || random.nextBoolean() ? 3 : 2;
            ItemStack[] cells = new ItemStack[width * width];
            Arrays.fill(cells, ItemStack.EMPTY);
            if (theme == 4 && random.nextInt(4) != 0) {
                // The diamond of the pot, sometimes spoiled.
                for (int at: new int[] {1, 3, 5, 7}) {
                    cells[at] = pool.get(random.nextInt(random.nextInt(8) == 0 ? pool.size() : 6));
                }
            } else if (theme == 5 && random.nextInt(4) != 0) {
                // A map within paper, sometimes spoiled.
                Arrays.fill(cells, pool.get(7));
                cells[4] = pool.get(random.nextInt(7));
            } else {
                int filled = 1 + random.nextInt(random.nextInt(5) == 0 ? cells.length : 3);
                for (int i = 0; i < filled; i++) {
                    cells[random.nextInt(cells.length)] = pool.get(random.nextInt(pool.size()));
                }
            }
            if ((theme == 4 || theme == 5) && random.nextInt(6) == 0) {
                cells[random.nextInt(cells.length)] = random.nextBoolean() ? ItemStack.EMPTY
                        : pool.get(random.nextInt(pool.size()));
            }
            add(cells, width, 700);
        }
        // The fireworks have their own draws, after the others, which stay as they are.
        fireworks(new Random(104));
        LINES.add(0, "# What vanilla 26.4.1 makes of a grid: see xtask/java/SpecialRecipes.java.");
        LINES.addAll(GRIDS);
        Files.write(Path.of(args[0]), LINES);
        System.out.println(GRIDS.size() + " grids " + new TreeMap<>(COUNTS));
    }
}
