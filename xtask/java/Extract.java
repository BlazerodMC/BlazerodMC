import com.google.gson.JsonNull;
import net.minecraft.commands.arguments.blocks.BlockStateParser;
import net.minecraft.core.component.DataComponentInitializers;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.Blocks;
import it.unimi.dsi.fastutil.objects.Object2IntMap;
import net.minecraft.world.level.block.FireBlock;
import net.minecraft.world.RandomizableContainer;
import net.minecraft.world.level.block.entity.BlockEntityType;
import net.minecraft.world.level.block.entity.BlockEntityTypes;
import com.mojang.serialization.JsonOps;
import net.minecraft.world.item.alchemy.Potion;
import java.util.Optional;
import net.minecraft.core.Holder;
import net.minecraft.core.particles.ParticleTypes;
import net.minecraft.world.effect.MobEffect;
import net.minecraft.world.effect.MobEffectInstance;
import com.google.gson.*;
import io.netty.buffer.ByteBuf;
import io.netty.buffer.ByteBufUtil;
import io.netty.buffer.Unpooled;
import java.io.ByteArrayOutputStream;
import java.io.DataOutputStream;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import java.util.function.Function;
import net.minecraft.SharedConstants;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.core.Registry;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.registries.Registries;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.sounds.SoundEvent;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.Level;
import net.minecraft.sounds.SoundEvents;
import net.minecraft.world.level.block.BonemealSource;
import net.minecraft.world.level.block.BonemealableBlock;
import net.minecraft.world.level.block.BasePressurePlateBlock;
import net.minecraft.world.level.block.ButtonBlock;
import net.minecraft.world.level.block.WeightedPressurePlateBlock;
import net.minecraft.world.level.block.DoorBlock;
import net.minecraft.world.level.block.VegetationBlock;
import net.minecraft.world.level.block.StemBlock;
import net.minecraft.world.level.block.AttachedStemBlock;
import net.minecraft.world.level.BlockGetter;
import net.minecraft.resources.ResourceKey;
import net.minecraft.tags.TagKey;
import net.minecraft.world.level.block.FenceGateBlock;
import net.minecraft.world.level.block.LeverBlock;
import net.minecraft.world.level.block.TrapDoorBlock;
import net.minecraft.world.level.block.entity.JigsawBlockEntity;
import net.minecraft.world.level.block.state.properties.BlockSetType;
import net.minecraft.world.level.block.state.properties.WoodType;
import net.minecraft.world.level.block.sounds.BlockSoundSet;
import net.minecraft.world.phys.BlockHitResult;
import net.minecraft.locale.Language;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.NbtAccounter;
import net.minecraft.nbt.NbtIo;
import net.minecraft.world.level.block.Mirror;
import net.minecraft.world.level.block.Rotation;
import net.minecraft.world.level.levelgen.structure.templatesystem.StructureTemplate;
import net.minecraft.nbt.Tag;
import net.minecraft.network.codec.ByteBufCodecs;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.common.ClientboundUpdateTagsPacket;
import net.minecraft.network.protocol.configuration.ClientboundRegistryDataPacket;
import net.minecraft.resources.Identifier;
import net.minecraft.resources.RegistryDataLoader;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.RegistryLayer;
import net.minecraft.server.network.config.SynchronizeRegistriesTask;
import net.minecraft.server.packs.repository.KnownPack;
import net.minecraft.server.packs.PackType;
import net.minecraft.server.packs.repository.ServerPacksSource;
import net.minecraft.server.packs.resources.MultiPackResourceManager;
import net.minecraft.tags.BlockTags;
import net.minecraft.tags.TagLoader;
import net.minecraft.util.valueproviders.ConstantInt;
import net.minecraft.util.valueproviders.IntProvider;
import net.minecraft.util.valueproviders.UniformInt;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.EntityTypes;
import net.minecraft.world.flag.FeatureFlags;
import net.minecraft.world.item.BlockItem;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStackTemplate;
import net.minecraft.world.item.StandingAndWallBlockItem;
import net.minecraft.world.item.context.BlockPlaceContext;
import net.minecraft.world.level.LevelReader;
import net.minecraft.world.level.ScheduledTickAccess;
import net.minecraft.util.RandomSource;
import net.minecraft.world.level.EmptyBlockGetter;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.SupportType;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.Vec3;
import net.minecraft.world.phys.shapes.CollisionContext;
import net.minecraft.world.phys.shapes.Shapes;
import net.minecraft.world.phys.shapes.VoxelShape;

/**
 * Writes the block and entity properties missing from the official reports, regroups those of
 * items, extracts the English and the data synchronized during configuration.
 */
@SuppressWarnings("deprecation")
public class Extract {
    static final EmptyBlockGetter LEVEL = EmptyBlockGetter.INSTANCE;
    static final BlockPos POS = BlockPos.ZERO;
    static final BlockPos OTHER_POS = new BlockPos(5, 0, 11);
    static final Map<List<Double>, Integer> SHAPES = new LinkedHashMap<>();
    static final Map<List<Double>, Integer> GRIDS = new LinkedHashMap<>();

    /**
     * The types of block entity whose class is a {@code RandomizableContainer}: read from how the
     * fields are declared, a block entity not being made before components are bound.
     */
    static List<BlockEntityType<?>> LOOTED;

    static List<BlockEntityType<?>> looted() {
        List<BlockEntityType<?>> looted = new ArrayList<>();
        try {
            for (var field: BlockEntityTypes.class.getDeclaredFields()) {
                if (field.getGenericType() instanceof java.lang.reflect.ParameterizedType declared
                        && declared.getActualTypeArguments()[0] instanceof Class<?> entity
                        && RandomizableContainer.class.isAssignableFrom(entity)) {
                    field.setAccessible(true);
                    looted.add((BlockEntityType<?>) field.get(null));
                }
            }
        } catch (IllegalAccessException e) {
            throw new IllegalStateException(e);
        }
        if (looted.isEmpty()) {
            throw new IllegalStateException("no container");
        }
        return looted;
    }

    /** The effects of each potion, in registry order, as {@code MobEffectInstance} writes them. */
    static JsonArray potions() {
        JsonArray potions = new JsonArray();
        for (Potion potion : BuiltInRegistries.POTION) {
            JsonArray effects = new JsonArray();
            for (MobEffectInstance effect : potion.getEffects()) {
                effects.add(MobEffectInstance.CODEC.encodeStart(JsonOps.INSTANCE, effect).getOrThrow());
            }
            JsonObject json = new JsonObject();
            json.addProperty("name", BuiltInRegistries.POTION.getKey(potion).toString());
            json.add("effects", effects);
            potions.add(json);
        }
        return potions;
    }

    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        bindTags();
        LOOTED = looted();
        Gson gson = new GsonBuilder().serializeNulls().create();
        Path out = Path.of(args[0]);
        RegistryAccess world = datapack();
        Files.writeString(out.resolve("block_properties.json"), gson.toJson(blocks(world)));
        Files.writeString(out.resolve("entity_properties.json"), gson.toJson(entities()));
        Files.writeString(out.resolve("items.json"), gson.toJson(items(Path.of(args[1]))));
        Files.writeString(out.resolve("en_us.json"), gson.toJson(translations()));
        Files.writeString(out.resolve("synced.json"), gson.toJson(synced()));
        Files.writeString(out.resolve("zones.json"), gson.toJson(zones()));
        Files.writeString(out.resolve("remainders.json"), gson.toJson(remainders()));
        Files.writeString(out.resolve("effects.json"), gson.toJson(effects()));
        Files.writeString(out.resolve("potions.json"), gson.toJson(potions()));
        Files.writeString(out.resolve("structure_templates.json"), gson.toJson(templates()));
        Files.writeString(out.resolve("points_of_interest.json"), gson.toJson(pointsOfInterest()));
    }

    /** The types of point of interest by name: tickets, valid range, states and tags of each. */
    static Map<String, Object[]> pointsOfInterest() {
        Map<String, Object[]> types = new TreeMap<>();
        for (var type: BuiltInRegistries.POINT_OF_INTEREST_TYPE) {
            var name = BuiltInRegistries.POINT_OF_INTEREST_TYPE.getKey(type).toString();
            var states = type.matchingStates().stream().map(Block::getId).sorted().toList();
            var tags = BuiltInRegistries.POINT_OF_INTEREST_TYPE.wrapAsHolder(type).tags()
                    .map(tag -> tag.location().toString()).sorted().toList();
            types.put(name, new Object[] {type.maxTickets(), type.validRange(), states, tags});
        }
        return types;
    }

    /**
     * The names that {@code Date.toString} gives to the time zones of this Java: identifier, winter
     * name, summer name and standard offset in minutes. Unnamed time zones, which it writes {@code
     * GMT+hh:mm}, are omitted.
     */
    static List<Object[]> zones() {
        // For a time zone with a single name, the offset at the start of 2027: getRawOffset gives
        // +01:00 for Africa/Windhoek.
        long at = java.time.Instant.parse("2027-01-01T00:00:00Z").toEpochMilli();
        List<Object[]> zones = new ArrayList<>();
        for (String id: new TreeSet<>(List.of(TimeZone.getAvailableIDs()))) {
            TimeZone zone = TimeZone.getTimeZone(id);
            String standard = zone.getDisplayName(false, TimeZone.SHORT, Locale.US);
            String summer = zone.getDisplayName(true, TimeZone.SHORT, Locale.US);
            int offset = standard.equals(summer) ? zone.getOffset(at): zone.getRawOffset();
            if (!standard.matches("GMT[+-].*")) {
                zones.add(new Object[] {id, standard, summer, offset / 60_000});
            }
        }
        return zones;
    }

    /** The folders of {@code data/minecraft/structure} whose templates the server places. */
    static final List<String> TEMPLATES =
            List.of(
                    "ancient_city", "bastion", "desert_well", "fossil", "igloo", "nether_fossils", "pillager_outpost",
                    "ruined_portal", "shipwreck", "spring", "trail_ruins",
                    "trial_chambers", "underwater_ruin", "village");

    /**
     * Each template as {@code StructureTemplate} loads it: its size, the states its blocks use, per
     * palette and then per mirror and rotation, and its blocks in vanilla's order with the state
     * they use and what their block entity holds. Every palette of a vanilla template has its
     * blocks at the same places in the same order: anything else stops the extraction.
     */
    static JsonObject templates() throws Exception {
        JsonObject all = new JsonObject();
        var repository = ServerPacksSource.createVanillaTrustedRepository();
        repository.reload();
        repository.setSelected(List.of("vanilla"));
        var resources = new MultiPackResourceManager(PackType.SERVER_DATA, repository.openAllSelected());
        // What a block entity holds is read by vanilla: its items need their components.
        var full = RegistryLayer.createRegistryAccess()
                .replaceFrom(RegistryLayer.WORLD, datapack().freeze())
                .compositeAccess();
        BuiltInRegistries.DATA_COMPONENT_INITIALIZERS.build(full)
                .forEach(DataComponentInitializers.PendingComponents::apply);
        for (String folder: TEMPLATES) {
            var found = resources.listResources("structure/" + folder, id -> id.getPath().endsWith(".nbt"));
            for (var entry: new TreeMap<>(found).entrySet()) {
                String path = entry.getKey().getPath();
                String name = path.substring("structure/".length(), path.length() - ".nbt".length());
                try (var in = entry.getValue().open()) {
                    all.add("minecraft:" + name, template(in, full));
                }
            }
        }
        return all;
    }

    static JsonObject template(InputStream in, RegistryAccess registries) throws Exception {
        CompoundTag tag = NbtIo.readCompressed(in, NbtAccounter.unlimitedHeap());
        StructureTemplate template = StructureTemplate.load(BuiltInRegistries.BLOCK, tag);
        var field = StructureTemplate.class.getDeclaredField("palettes");
        field.setAccessible(true);
        var palettes = (List<?>) field.get(template);
        List<List<StructureTemplate.StructureBlockInfo>> blocks = new ArrayList<>();
        for (Object palette: palettes) {
            blocks.add(((StructureTemplate.Palette) palette).blocks());
        }
        // The states of one block in every palette, numbered in the order they appear.
        Map<List<BlockState>, Integer> states = new LinkedHashMap<>();
        JsonArray placed = new JsonArray();
        for (int i = 0; i < blocks.get(0).size(); i++) {
            var first = blocks.get(0).get(i);
            List<BlockState> of = new ArrayList<>();
            for (var palette: blocks) {
                var info = palette.get(i);
                if (palette.size() != blocks.get(0).size() || !info.pos().equals(first.pos())
                        || !Objects.equals(info.nbt(), first.nbt())) {
                    throw new IllegalStateException("palettes differ");
                }
                of.add(info.state());
            }
            JsonArray block = new JsonArray();
            block.add(first.pos().getX());
            block.add(first.pos().getY());
            block.add(first.pos().getZ());
            block.add(states.computeIfAbsent(of, key -> states.size()));
            if (first.nbt() != null) {
                block.add(marker(first));
                CompoundTag data = data(first, of.get(0), registries);
                if (data != null) {
                    var bytes = new ByteArrayOutputStream();
                    NbtIo.write(data, new DataOutputStream(bytes));
                    JsonArray array = new JsonArray();
                    for (byte b: bytes.toByteArray()) {
                        array.add(b & 255);
                    }
                    block.add(array);
                }
            }
            placed.add(block);
        }
        JsonArray turned = new JsonArray();
        for (int palette = 0; palette < blocks.size(); palette++) {
            JsonArray each = new JsonArray();
            for (var of: states.keySet()) {
                JsonArray ids = new JsonArray();
                for (Mirror mirror: Mirror.values()) {
                    for (Rotation rotation: Rotation.values()) {
                        ids.add(Block.getId(of.get(palette).mirror(mirror).rotate(rotation)));
                    }
                }
                each.add(ids);
            }
            turned.add(each);
        }
        JsonObject json = new JsonObject();
        JsonArray size = new JsonArray();
        size.add(template.getSize().getX());
        size.add(template.getSize().getY());
        size.add(template.getSize().getZ());
        json.add("size", size);
        json.add("palettes", turned);
        json.add("blocks", placed);
        json.add("jigsaws", jigsaws(blocks.get(0), states));
        json.add("entities", entities(tag));
        return json;
    }

    /** The entities in the order of the template: place, block, and what was saved of it. */
    static JsonArray entities(CompoundTag template) throws Exception {
        JsonArray entities = new JsonArray();
        for (Tag one: template.getListOrEmpty("entities")) {
            CompoundTag entity = (CompoundTag) one;
            JsonArray each = new JsonArray();
            for (int axis = 0; axis < 3; axis++) {
                each.add(entity.getListOrEmpty("pos").getDoubleOr(axis, 0));
            }
            for (int axis = 0; axis < 3; axis++) {
                each.add(entity.getListOrEmpty("blockPos").getIntOr(axis, 0));
            }
            var bytes = new ByteArrayOutputStream();
            NbtIo.write(entity.getCompoundOrEmpty("nbt"), new DataOutputStream(bytes));
            JsonArray array = new JsonArray();
            for (byte b: bytes.toByteArray()) {
                array.add(b & 255);
            }
            each.add(array);
            entities.add(each);
        }
        return entities;
    }

    /**
     * The jigsaw blocks in the order of the template: place, state in the palette, name, pool,
     * target, whether it may roll, both priorities, and the states of what it becomes under
     * each mirror and rotation, or null for nothing.
     */
    static JsonArray jigsaws(
            List<StructureTemplate.StructureBlockInfo> blocks, Map<List<BlockState>, Integer> states)
            throws Exception {
        JsonArray all = new JsonArray();
        for (var info: blocks) {
            if (!info.state().is(Blocks.JIGSAW)) {
                continue;
            }
            var jigsaw = StructureTemplate.JigsawBlockInfo.parse(info);
            JsonArray json = new JsonArray();
            json.add(info.pos().getX());
            json.add(info.pos().getY());
            json.add(info.pos().getZ());
            json.add(states.get(List.of(info.state())));
            json.add(jigsaw.name().toString());
            json.add(jigsaw.pool().identifier().toString());
            json.add(jigsaw.target().toString());
            json.add(jigsaw.jointType() == JigsawBlockEntity.JointType.ROLLABLE);
            json.add(jigsaw.placementPriority());
            json.add(jigsaw.selectionPriority());
            BlockState becomes = BlockStateParser.parseForBlock(
                            BuiltInRegistries.BLOCK,
                            info.nbt().getStringOr("final_state", "minecraft:air"),
                            false)
                    .blockState();
            if (becomes.is(Blocks.STRUCTURE_VOID)) {
                json.add(JsonNull.INSTANCE);
            } else {
                JsonArray turned = new JsonArray();
                for (Mirror mirror: Mirror.values()) {
                    for (Rotation rotation: Rotation.values()) {
                        turned.add(Block.getId(becomes.mirror(mirror).rotate(rotation)));
                    }
                }
                json.add(turned);
            }
            all.add(json);
        }
        return all;
    }

    /**
     * The metadata of a data marker, the loot table of a container, or nothing for any other
     * block entity.
     */
    static String marker(StructureTemplate.StructureBlockInfo info) {
        CompoundTag nbt = info.nbt();
        if (info.state().is(Blocks.STRUCTURE_BLOCK) && nbt.getStringOr("mode", "").equals("DATA")) {
            return nbt.getStringOr("metadata", "");
        }
        return nbt.getStringOr("LootTable", "");
    }

    /**
     * What a block entity holds besides what {@link #marker} gives and its kind, as vanilla
     * saves it once it has loaded it, or null. A block whose data nothing would place stops
     * the extraction.
     */
    static CompoundTag data(
            StructureTemplate.StructureBlockInfo info, BlockState state, RegistryAccess registries) {
        if (info.state().is(Blocks.STRUCTURE_BLOCK) || info.state().is(Blocks.JIGSAW)) {
            return null;
        }
        CompoundTag held = info.nbt().copy();
        held.remove("LootTable");
        if (held.getListOrEmpty("Items").isEmpty()) {
            held.remove("Items");
        }
        if (held.getCompoundOrEmpty("components").isEmpty()) {
            held.remove("components");
        }
        if (held.keySet().equals(Set.of("id"))) {
            return null;
        }
        if (!Set.of(
                        "minecraft:furnace", "minecraft:smoker", "minecraft:blast_furnace",
                        "minecraft:brewing_stand", "minecraft:campfire", "minecraft:banner",
                        "minecraft:sign", "minecraft:vault", "minecraft:trial_spawner", "minecraft:hopper",
                        "minecraft:dispenser", "minecraft:decorated_pot", "minecraft:mob_spawner", "minecraft:comparator",
                        "minecraft:chest")
                .contains(held.getStringOr("id", ""))) {
            throw new IllegalStateException("block entity with data");
        }
        CompoundTag saved = BlockEntity.loadStatic(BlockPos.ZERO, state, info.nbt().copy(), registries)
                .saveWithFullMetadata(registries);
        // Where it is is given when it is placed, and its loot table with a seed of its own.
        for (String key: List.of("x", "y", "z", "LootTable", "LootTableSeed")) {
            saved.remove(key);
        }
        // Vanilla drops with a log what it cannot read.
        if (saved.getListOrEmpty("Items").size() != held.getListOrEmpty("Items").size()) {
            throw new IllegalStateException("block entity which loses items");
        }
        return saved;
    }

    /**
     * What configuration sends to the client, taken from the packets of {@code
     * SynchronizeRegistriesTask}: registries and entries in send order, then tags.
     */
    static RegistryAccess datapack() {
        var repository = ServerPacksSource.createVanillaTrustedRepository();
        repository.reload();
        repository.setSelected(List.of("vanilla"));
        var resources = new MultiPackResourceManager(PackType.SERVER_DATA, repository.openAllSelected());
        var layers = RegistryLayer.createRegistryAccess();
        var context = layers.getAccessForLoading(RegistryLayer.WORLD).listRegistries().toList();
        return RegistryDataLoader.load(resources, context, RegistryDataLoader.WORLD_REGISTRIES, Runnable::run)
                .join();
    }

    static JsonObject synced() {
        var repository = ServerPacksSource.createVanillaTrustedRepository();
        repository.reload();
        repository.setSelected(List.of("vanilla"));
        var resources = new MultiPackResourceManager(PackType.SERVER_DATA, repository.openAllSelected());
        var layers = RegistryLayer.createRegistryAccess();
        // The static tags are already bound by bindTags.
        var context = layers.getAccessForLoading(RegistryLayer.WORLD).listRegistries().toList();
        var world = RegistryDataLoader.load(resources, context, RegistryDataLoader.WORLD_REGISTRIES, Runnable::run)
                .join();
        layers = layers.replaceFrom(RegistryLayer.WORLD, world);
        List<KnownPack> known = resources.listPacks()
                .flatMap(pack -> pack.location().knownPackInfo().stream())
                .toList();
        var task = new SynchronizeRegistriesTask(known, layers);
        List<Packet<?>> full = new ArrayList<>();
        List<Packet<?>> omitted = new ArrayList<>();
        task.handleResponse(List.of(), full::add);
        task.handleResponse(known, omitted::add);

        JsonObject root = new JsonObject();
        JsonArray packs = new JsonArray();
        for (KnownPack pack: known) {
            JsonArray json = new JsonArray();
            json.add(pack.namespace());
            json.add(pack.id());
            json.add(pack.version());
            packs.add(json);
        }
        root.add("known_packs", packs);
        JsonArray features = new JsonArray();
        FeatureFlags.REGISTRY.toNames(FeatureFlags.DEFAULT_FLAGS).stream()
                .map(Identifier::toString)
                .sorted()
                .forEach(features::add);
        root.add("features", features);
        JsonArray registries = new JsonArray();
        JsonObject tags = new JsonObject();
        for (int i = 0; i < full.size(); i++) {
            if (full.get(i) instanceof ClientboundRegistryDataPacket data) {
                var skipped = ((ClientboundRegistryDataPacket) omitted.get(i)).entries();
                JsonArray entries = new JsonArray();
                for (int j = 0; j < data.entries().size(); j++) {
                    var entry = data.entries().get(j);
                    ByteBuf buffer = Unpooled.buffer();
                    ByteBufCodecs.TAG.encode(buffer, stable(entry.data().orElseThrow()));
                    JsonObject json = new JsonObject();
                    json.addProperty("name", entry.id().toString());
                    json.addProperty("known", skipped.get(j).data().isEmpty());
                    json.addProperty("nbt", ByteBufUtil.hexDump(buffer));
                    entries.add(json);
                }
                JsonObject registry = new JsonObject();
                registry.addProperty("name", data.registry().identifier().toString());
                registry.add("entries", entries);
                registries.add(registry);
            } else {
                // Vanilla orders registries by identity and tags by hashing: sorted here.
                ((ClientboundUpdateTagsPacket) full.get(i)).tags().entrySet().stream()
                        .sorted(Comparator.comparing(entry -> entry.getKey().identifier()))
                        .forEach(registry -> {
                            JsonObject byName = new JsonObject();
                            new TreeMap<>(registry.getValue().tags()).forEach((name, list) -> {
                                JsonArray ids = new JsonArray();
                                list.forEach((int id) -> ids.add(id));
                                byName.add(name.toString(), ids);
                            });
                            tags.add(registry.getKey().identifier().toString(), byName);
                        });
            }
        }
        root.add("registries", registries);
        root.add("tags", tags);
        return root;
    }

    /**
     * Environment attributes and timeline tracks go through {@code Map.copyOf}, whose order is
     * drawn at random on each launch: two keys of the same {@code CompoundTag} bucket then swap
     * places. Reinserting them sorted gives one of vanilla's orders, always the same.
     */
    static Tag stable(Tag tag) {
        if (tag instanceof CompoundTag root) {
            for (String key: List.of("attributes", "tracks")) {
                root.getCompound(key).ifPresent(map -> {
                    CompoundTag sorted = new CompoundTag();
                    map.keySet().stream().sorted().forEach(name -> sorted.put(name, map.get(name)));
                    root.put(key, sorted);
                });
            }
        }
        return tag;
    }

    /** The server table: renamed keys applied, {@code %d} formats turned into {@code %s}. */
    static Map<String, String> translations() throws Exception {
        Map<String, String> translations = new TreeMap<>();
        Set<String> keys = new HashSet<>(lang("en_us").keySet());
        lang("deprecated").getAsJsonObject("renamed").asMap().values().forEach(key -> keys.add(key.getAsString()));
        for (String key: keys) {
            if (Language.getInstance().has(key)) {
                translations.put(key, Language.getInstance().getOrDefault(key));
            }
        }
        return translations;
    }

    static JsonObject lang(String name) throws Exception {
        try (var stream = Language.class.getResourceAsStream("/assets/minecraft/lang/" + name + ".json")) {
            return JsonParser.parseString(new String(stream.readAllBytes(), StandardCharsets.UTF_8)).getAsJsonObject();
        }
    }

    /** Some properties, such as suffocation, depend on the tags of the vanilla datapack. */
    static void bindTags() {
        var pack = ServerPacksSource.createVanillaPackSource().fullResources();
        var resources = new MultiPackResourceManager(PackType.SERVER_DATA, List.of(pack));
        var registries = RegistryAccess.fromRegistryOfRegistries(BuiltInRegistries.REGISTRY);
        TagLoader.loadTagsForExistingRegistries(resources, registries).forEach(Registry.PendingTags::apply);
    }

    static JsonObject items(Path reports) throws Exception {
        JsonObject items = new JsonObject();
        for (var key: BuiltInRegistries.ITEM.keySet()) {
            String report = Files.readString(reports.resolve(key.getPath() + ".json"));
            items.add(key.toString(), JsonParser.parseString(report).getAsJsonObject().get("components"));
        }
        return items;
    }

    /**
     * What an item leaves in the crafting grid. Fails if a remainder carries components or a count,
     * or if an item is disabled by default: the recipe engine ignores both cases.
     */
    static JsonObject remainders() {
        JsonObject remainders = new JsonObject();
        for (Item item : BuiltInRegistries.ITEM) {
            if (!item.isEnabled(FeatureFlags.DEFAULT_FLAGS)) {
                throw new IllegalStateException("disabled item: " + item);
            }
            ItemStackTemplate remainder = item.getCraftingRemainder();
            if (remainder != null) {
                if (remainder.count() != 1 || !remainder.components().isEmpty()) {
                    throw new IllegalStateException("unexpected remainder: " + item);
                }
                remainders.addProperty(
                        BuiltInRegistries.ITEM.getKey(item).toString(),
                        BuiltInRegistries.ITEM.getKey(remainder.item().value()).toString());
            }
        }
        return remainders;
    }

    /** What {@code MobEffects} declares of each effect, in registry order. */
    static JsonArray effects() throws Exception {
        var sound = MobEffect.class.getDeclaredField("soundOnAdded");
        sound.setAccessible(true);
        JsonArray effects = new JsonArray();
        for (MobEffect effect : BuiltInRegistries.MOB_EFFECT) {
            JsonObject json = new JsonObject();
            json.addProperty("name", BuiltInRegistries.MOB_EFFECT.getKey(effect).toString());
            json.addProperty("category", effect.getCategory().name());
            json.addProperty("color", effect.getColor());
            json.addProperty("instantaneous", effect.isInstantaneous());
            JsonArray blend = new JsonArray();
            blend.add(effect.getBlendInDurationTicks());
            blend.add(effect.getBlendOutDurationTicks());
            blend.add(effect.getBlendOutAdvanceTicks());
            json.add("blend", blend);
            // Without a particle of its own, the effect shows `entity_effect` in its colour.
            var holder = BuiltInRegistries.MOB_EFFECT.wrapAsHolder(effect);
            var particle = effect.createParticleOptions(new MobEffectInstance(holder)).getType();
            json.addProperty(
                    "particle",
                    particle == ParticleTypes.ENTITY_EFFECT
                            ? null
                            : BuiltInRegistries.PARTICLE_TYPE.getKey(particle).toString());
            var added = (Optional<?>) sound.get(effect);
            json.addProperty(
                    "sound",
                    added.map(event -> ((SoundEvent) event).location().toString()).orElse(null));
            JsonArray modifiers = new JsonArray();
            effect.createModifiers(0, (attribute, modifier) -> {
                JsonObject one = new JsonObject();
                one.addProperty("attribute", attribute.unwrapKey().orElseThrow().identifier().toString());
                one.addProperty("id", modifier.id().toString());
                one.addProperty("amount", modifier.amount());
                one.addProperty("operation", modifier.operation().getSerializedName());
                modifiers.add(one);
            });
            json.add("modifiers", modifiers);
            effects.add(json);
        }
        return effects;
    }

    static JsonObject blocks(RegistryAccess world) {
        JsonObject blocks = new JsonObject();
        for (Block block: BuiltInRegistries.BLOCK) {
            JsonObject json = new JsonObject();
            json.addProperty("class", block.getClass().getSimpleName());
            json.addProperty("explosion_resistance", block.getExplosionResistance());
            json.addProperty("friction", block.getFriction());
            json.addProperty("speed_factor", block.getSpeedFactor());
            json.addProperty("jump_factor", block.getJumpFactor());
            json.addProperty("bounce_restitution", block.getBounceRestitution());
            json.addProperty("fall_distance_reduction", block.getFallDistanceReduction());
            json.addProperty("dynamic_shape", block.hasDynamicShape());
            // The class each placement rule of the block comes from: an overriding subclass shows.
            json.addProperty("placement", declaring(block, "getStateForPlacement", BlockPlaceContext.class));
            json.addProperty(
                    "survival", declaring(block, "canSurvive", BlockState.class, LevelReader.class, BlockPos.class));
            json.addProperty(
                    "replacement", declaring(block, "canBeReplaced", BlockState.class, BlockPlaceContext.class));
            json.addProperty(
                    "shape_update",
                    declaring(
                            block,
                            "updateShape",
                            BlockState.class,
                            LevelReader.class,
                            ScheduledTickAccess.class,
                            BlockPos.class,
                            Direction.class,
                            BlockPos.class,
                            BlockState.class,
                            RandomSource.class));
            if (block instanceof VegetationBlock) {
                support(block, json);
            }
            json.addProperty(
                    "random_tick",
                    declaring(block, "randomTick", BlockState.class, ServerLevel.class, BlockPos.class,
                            RandomSource.class));
            json.addProperty(
                    "bonemeal",
                    block instanceof BonemealableBlock
                            ? declaring(block, "performBonemeal", ServerLevel.class, RandomSource.class,
                                    BlockPos.class, BlockState.class, BonemealSource.class)
                            : "");
            json.addProperty("item", BuiltInRegistries.ITEM.getId(block.asItem()));
            block.getLootTable().ifPresent(key -> json.addProperty("loot_table", key.identifier().toString()));
            experience(block, json);
            flammability(block, json);
            // The class that answers a right click, `BlockBehaviour` for none.
            String withItem = declaring(
                    block,
                    "useItemOn",
                    ItemStack.class,
                    BlockState.class,
                    Level.class,
                    BlockPos.class,
                    Player.class,
                    InteractionHand.class,
                    BlockHitResult.class);
            String without = declaring(
                    block,
                    "useWithoutItem",
                    BlockState.class,
                    Level.class,
                    BlockPos.class,
                    Player.class,
                    BlockHitResult.class);
            json.addProperty("interaction", withItem.equals("BlockBehaviour") ? without : withItem);
            json.add("place_sound", blockSound(block, world, BlockSoundSet::placeSound));
            json.add("fall_sound", blockSound(block, world, BlockSoundSet::fallSound));
            json.add("opening", opening(block));
            block.getLootTable().ifPresent(key -> json.addProperty("loot_table", key.identifier().toString()));
            experience(block, json);
            JsonArray states = new JsonArray();
            for (BlockState state: block.getStateDefinition().getPossibleStates()) {
                states.add(state(state));
            }
            json.add("states", states);
            blocks.add(BuiltInRegistries.BLOCK.getKey(block).toString(), json);
        }
        JsonArray shapes = new JsonArray();
        for (List<Double> shape: SHAPES.keySet()) {
            JsonArray boxes = new JsonArray();
            shape.forEach(boxes::add);
            shapes.add(boxes);
        }
        JsonObject root = new JsonObject();
        root.add("shapes", shapes);
        JsonArray grids = new JsonArray();
        for (List<Double> grid: GRIDS.keySet()) {
            JsonArray values = new JsonArray();
            grid.forEach(values::add);
            grids.add(values);
        }
        root.add("grids", grids);
        root.add("blocks", blocks);
        root.add("block_items", blockItems());
        return root;
    }

    /** A sound of the block's sound set: id, then the volume and pitch of the set. */
    static JsonElement blockSound(Block block, RegistryAccess world,
            Function<BlockSoundSet, Optional<Holder<SoundEvent>>> which) {
        var set = block.defaultBlockState().getSounds()
                .map(key -> world.lookupOrThrow(Registries.BLOCK_SOUND_SET).getOrThrow(key).value());
        var sound = set.flatMap(which);
        if (sound.isEmpty()) {
            return JsonNull.INSTANCE;
        }
        SoundEvent event = sound.get().value();
        if (event.fixedRange().isPresent()) {
            throw new IllegalStateException("fixed range of " + event.location());
        }
        JsonArray json = new JsonArray();
        json.add(BuiltInRegistries.SOUND_EVENT.getId(event));
        json.add(set.get().volume());
        json.add(set.get().pitch());
        return json;
    }

    /**
     * What a hand does to a door, a trapdoor, a fence gate or a lever: whether it may, and the
     * sounds of opening and closing.
     */
    static JsonElement opening(Block block) {
        try {
            return switch (block) {
                case DoorBlock door -> opening(door.type().canOpenByHand(), door.type().doorOpen(),
                        door.type().doorClose());
                case TrapDoorBlock trapdoor -> {
                    var type = TrapDoorBlock.class.getDeclaredMethod("getType");
                    type.setAccessible(true);
                    var set = (BlockSetType) type.invoke(trapdoor);
                    yield opening(set.canOpenByHand(), set.trapdoorOpen(), set.trapdoorClose());
                }
                case FenceGateBlock gate -> {
                    var type = FenceGateBlock.class.getDeclaredField("type");
                    type.setAccessible(true);
                    var wood = (WoodType) type.get(gate);
                    yield opening(true, wood.fenceGateOpen(), wood.fenceGateClose());
                }
                case LeverBlock lever -> opening(true, SoundEvents.LEVER_CLICK, SoundEvents.LEVER_CLICK);
                case ButtonBlock button -> {
                    var type = ButtonBlock.class.getDeclaredField("type");
                    type.setAccessible(true);
                    var set = (BlockSetType) type.get(button);
                    var ticks = ButtonBlock.class.getDeclaredField("ticksToStayPressed");
                    ticks.setAccessible(true);
                    var json = opening(true, set.buttonClickOn(), set.buttonClickOff()).getAsJsonArray();
                    json.add(ticks.getInt(button));
                    yield json;
                }
                case BasePressurePlateBlock plate -> plate(plate);
                default -> JsonNull.INSTANCE;
            };
        } catch (ReflectiveOperationException e) {
            throw new IllegalStateException(e);
        }
    }

    /** A pressure plate: its sounds, how long it stays down, and what presses it. */
    static JsonElement plate(BasePressurePlateBlock plate) throws ReflectiveOperationException {
        var type = BasePressurePlateBlock.class.getDeclaredField("type");
        type.setAccessible(true);
        var set = (BlockSetType) type.get(plate);
        var time = declared(plate.getClass(), "getPressedTime");
        time.setAccessible(true);
        var json = opening(false, set.pressurePlateClickOn(), set.pressurePlateClickOff()).getAsJsonArray();
        json.add((int) time.invoke(plate));
        if (plate instanceof WeightedPressurePlateBlock) {
            var weight = WeightedPressurePlateBlock.class.getDeclaredField("maxWeight");
            weight.setAccessible(true);
            json.add(weight.getInt(plate));
        } else {
            json.add(set.pressurePlateSensitivity() == BlockSetType.PressurePlateSensitivity.MOBS ? "mobs" : "everything");
        }
        return json;
    }

    /** The method of this name without parameters, from the class or one it extends. */
    static java.lang.reflect.Method declared(Class<?> from, String name) throws NoSuchMethodException {
        for (Class<?> at = from; at != null; at = at.getSuperclass()) {
            for (var method : at.getDeclaredMethods()) {
                if (method.getName().equals(name) && method.getParameterCount() == 0) {
                    return method;
                }
            }
        }
        throw new NoSuchMethodException(name);
    }

    static JsonElement opening(boolean byHand, SoundEvent open, SoundEvent close) {
        JsonArray json = new JsonArray();
        json.add(byHand);
        json.add(BuiltInRegistries.SOUND_EVENT.getId(open));
        json.add(BuiltInRegistries.SOUND_EVENT.getId(close));
        return json;
    }

    /** What a plant stands on: the class of its {@code mayPlaceOn}, and its tag if it is its own. */
    static void support(Block block, JsonObject json) {
        json.addProperty(
                "soil", declaring(block, "mayPlaceOn", BlockState.class, BlockGetter.class, BlockPos.class));
        Object tag = member(block, block instanceof StemBlock ? "stemSupportBlocks" : "supportBlocks");
        if (tag != null) {
            json.addProperty("soil_tag", ((TagKey<?>) tag).location().toString());
        }
        if (block instanceof StemBlock) {
            Object fruitTag = member(block, "fruitSupportBlocks");
            json.addProperty("fruit_tag", ((TagKey<?>) fruitTag).location().toString());
        }
        if (block instanceof AttachedStemBlock || block instanceof StemBlock) {
            JsonArray stem = new JsonArray();
            String first = block instanceof StemBlock ? "attachedStem" : "stem";
            for (String name : List.of(first, "fruit")) {
                ResourceKey<?> key = (ResourceKey<?>) member(block, name);
                stem.add(BuiltInRegistries.BLOCK.getId(BuiltInRegistries.BLOCK.getValue(key.identifier())));
            }
            json.add("stem", stem);
        }
    }

    /** The field {@code name} that the class of the block declares, null without one. */
    static Object member(Block block, String name) {
        try {
            var field = block.getClass().getDeclaredField(name);
            field.setAccessible(true);
            return field.get(block);
        } catch (NoSuchFieldException absent) {
            return null;
        } catch (IllegalAccessException refused) {
            throw new IllegalStateException(refused);
        }
    }

    static String declaring(Block block, String name, Class<?>... parameters) {
        for (Class<?> type = block.getClass(); type != null; type = type.getSuperclass()) {
            try {
                type.getDeclaredMethod(name, parameters);
                return type.getSimpleName();
            } catch (NoSuchMethodException absent) {
                // The parent class, then.
            }
        }
        throw new IllegalStateException(name);
    }

    /** What each block item places: its class, its block, and its wall block if it has one. */
    static JsonArray blockItems() {
        JsonArray items = new JsonArray();
        for (Item item : BuiltInRegistries.ITEM) {
            if (!(item instanceof BlockItem blockItem)) {
                continue;
            }
            JsonObject json = new JsonObject();
            json.addProperty("item", BuiltInRegistries.ITEM.getId(item));
            json.addProperty("class", item.getClass().getSimpleName());
            json.addProperty("block", BuiltInRegistries.BLOCK.getId(blockItem.getBlock()));
            if (item instanceof StandingAndWallBlockItem) {
                json.addProperty("wall", BuiltInRegistries.BLOCK.getId((Block) field(item, "wallBlock")));
                json.addProperty("attachment", ((Direction) field(item, "attachmentDirection")).ordinal());
            }
            items.add(json);
        }
        return items;
    }

    static Object field(Object owner, String name) {
        try {
            var field = StandingAndWallBlockItem.class.getDeclaredField(name);
            field.setAccessible(true);
            return field.get(owner);
        } catch (ReflectiveOperationException e) {
            throw new IllegalStateException(e);
        }
    }

    /** How readily `FireBlock` catches and consumes the block. */
    static void flammability(Block block, JsonObject json) {
        try {
            var odds = new JsonArray();
            for (String name : new String[] {"igniteOdds", "burnOdds"}) {
                var field = FireBlock.class.getDeclaredField(name);
                field.setAccessible(true);
                odds.add(((Object2IntMap<?>) field.get(Blocks.FIRE)).getInt(block));
            }
            json.add("flammability", odds);
        } catch (ReflectiveOperationException e) {
            throw new IllegalStateException(e);
        }
    }

    /** The range of `xpRange`, for the blocks that drop experience through it. */
    static void experience(Block block, JsonObject json) {
        for (Class<?> type = block.getClass(); type != Block.class; type = type.getSuperclass()) {
            try {
                var field = type.getDeclaredField("xpRange");
                field.setAccessible(true);
                IntProvider range = (IntProvider) field.get(block);
                if (!(range instanceof ConstantInt || range instanceof UniformInt)) {
                    throw new IllegalStateException("unexpected experience of " + block);
                }
                JsonArray ends = new JsonArray();
                ends.add(range.minInclusive());
                ends.add(range.maxInclusive());
                json.add("experience", ends);
                return;
            } catch (NoSuchFieldException absent) {
                // Declared by a parent, or not at all.
            } catch (IllegalAccessException e) {
                throw new IllegalStateException(e);
            }
        }
    }

    /** The state a quarter turn makes of it; a half and three quarters must be quarters again. */
    static int turned(BlockState state) {
        BlockState quarter = state.rotate(Rotation.CLOCKWISE_90);
        BlockState half = quarter.rotate(Rotation.CLOCKWISE_90);
        if (half != state.rotate(Rotation.CLOCKWISE_180)
                || half.rotate(Rotation.CLOCKWISE_90) != state.rotate(Rotation.COUNTERCLOCKWISE_90)) {
            throw new IllegalStateException("a turn of " + state + " is not made of quarters");
        }
        return Block.getId(quarter);
    }

    static JsonObject state(BlockState state) {
        JsonObject json = new JsonObject();
        json.addProperty("id", Block.getId(state));
        json.addProperty("turned", turned(state));
        json.addProperty("destroy_speed", state.getDestroySpeed(LEVEL, POS));
        json.addProperty("light_emission", state.getLightEmission());
        json.addProperty("light_dampening", state.getLightDampening());
        json.addProperty("propagates_skylight_down", state.propagatesSkylightDown());
        json.addProperty("shape_light_occlusion", state.useShapeForLightOcclusion());
        json.addProperty("air", state.isAir());
        json.addProperty("blocks_motion_in_heightmap", state.is(BlockTags.BLOCKS_MOTION_IN_HEIGHTMAP));
        json.addProperty(
                "blocks_motion_in_heightmap_no_leaves", state.is(BlockTags.BLOCKS_MOTION_IN_HEIGHTMAP_NO_LEAVES));
        json.addProperty("legacy_solid", state.isSolid());
        json.addProperty("possible_to_respawn_in", state.getBlock().isPossibleToRespawnInThis(state));
        json.addProperty("legacy_liquid", state.liquid());
        json.addProperty("solid_render", state.isSolidRender());
        json.addProperty(
                "pathfindable_land",
                state.isPathfindable(net.minecraft.world.level.pathfinder.PathComputationType.LAND));
        json.addProperty("can_occlude", state.canOcclude());
        json.addProperty("replaceable", state.canBeReplaced());
        json.addProperty("ignited_by_lava", state.ignitedByLava());
        json.addProperty("requires_tool", state.requiresCorrectToolForDrops());
        json.addProperty("random_ticks", state.isRandomlyTicking());
        json.addProperty("block_entity", state.hasBlockEntity());
        // Whose loot a structure gives a seed to.
        json.addProperty("loot_container", LOOTED.stream().anyMatch(type -> type.isValid(state)));
        json.addProperty("offset", state.hasOffsetFunction());
        json.addProperty("redstone_conductor", state.isRedstoneConductor(LEVEL, POS));
        // Which types a block takes on it differs for a few blocks and types only; this is the
        // answer for a type with no exception of its own.
        json.addProperty("valid_spawn", state.isValidSpawn(LEVEL, POS, EntityTypes.ZOMBIE));
        json.addProperty("suffocating", state.isSuffocating(LEVEL, POS));
        json.addProperty("signal_source", state.isSignalSource());
        json.addProperty("analog_output", state.hasAnalogOutputSignal());
        json.addProperty("push_reaction", state.getPistonPushReaction().name());
        json.addProperty("instrument", state.instrument().name());
        json.addProperty("map_color", state.getMapColor(LEVEL, POS).id);
        json.addProperty("fluid", BuiltInRegistries.FLUID.getKey(state.getFluidState().getType()).toString());
        json.addProperty("fluid_amount", state.getFluidState().getAmount());
        json.addProperty("fluid_falling", state.getFluidState().isFalling());
        shape(json, "collision", state, pos -> state.getCollisionShape(LEVEL, pos, CollisionContext.empty()));
        json.addProperty("collision_grid", grid(state, json.get("collision_offset").getAsBoolean()));
        shape(json, "outline", state, pos -> state.getShape(LEVEL, pos, CollisionContext.empty()));
        shape(json, "support", state, pos -> state.getBlockSupportShape(LEVEL, pos));
        json.addProperty("occlusion", index(boxes(state.getOcclusionShape(), Vec3.ZERO)));
        int sturdy = 0;
        for (Direction direction: Direction.values()) {
            for (SupportType type: SupportType.values()) {
                if (state.isFaceSturdy(LEVEL, POS, direction, type)) {
                    sturdy |= 1 << direction.ordinal() * SupportType.values().length + type.ordinal();
                }
            }
        }
        json.addProperty("sturdy_faces", sturdy);
        return json;
    }

    /** Shape without its offset; `<name>_offset` says whether vanilla offsets it by position. */
    static void shape(JsonObject json, String name, BlockState state, Function<BlockPos, VoxelShape> shape) {
        List<Double> boxes = boxes(shape.apply(POS), Vec3.ZERO);
        boolean moves = !boxes.equals(boxes(shape.apply(OTHER_POS), Vec3.ZERO));
        if (moves) {
            boxes = boxes(shape.apply(POS), state.getOffset(POS));
            if (!boxes.equals(boxes(shape.apply(OTHER_POS), state.getOffset(OTHER_POS)))) {
                throw new IllegalStateException("Shape that depends on the position: " + state);
            }
        }
        json.addProperty(name, index(boxes));
        json.addProperty(name + "_offset", moves);
    }

    /**
     * The planes that divide the collision shape, without its offset: a "vanilla full block" flag,
     * then for each axis their number and values. They matter beyond the boxes: a box already
     * inside the shape stops at the next plane.
     */
    static int grid(BlockState state, boolean moves) {
        VoxelShape shape = state.getCollisionShape(LEVEL, POS, CollisionContext.empty());
        Vec3 offset = moves ? state.getOffset(POS): Vec3.ZERO;
        List<Double> grid = new ArrayList<>();
        grid.add(shape == Shapes.block() ? 1.0: 0.0);
        for (Direction.Axis axis: Direction.Axis.VALUES) {
            var coords = shape.getCoords(axis);
            grid.add((double) coords.size());
            for (double v: coords) {
                grid.add(moves ? Math.round((v - offset.get(axis)) * 1e6) / 1e6: v);
            }
        }
        GRIDS.putIfAbsent(grid, GRIDS.size());
        return GRIDS.get(grid);
    }

    /** Six numbers per box, rounded to erase the error left by removing the offset. */
    static List<Double> boxes(VoxelShape shape, Vec3 offset) {
        List<Double> boxes = new ArrayList<>();
        for (AABB box: shape.toAabbs()) {
            AABB base = box.move(offset.scale(-1));
            for (double v: new double[] {base.minX, base.minY, base.minZ, base.maxX, base.maxY, base.maxZ}) {
                boxes.add(offset == Vec3.ZERO ? v: Math.round(v * 1e6) / 1e6);
            }
        }
        return boxes;
    }

    static int index(List<Double> boxes) {
        SHAPES.putIfAbsent(boxes, SHAPES.size());
        return SHAPES.get(boxes);
    }

    static JsonObject entities() {
        JsonObject entities = new JsonObject();
        for (EntityType<?> type: BuiltInRegistries.ENTITY_TYPE) {
            JsonObject json = new JsonObject();
            json.addProperty("width", type.getWidth());
            json.addProperty("height", type.getHeight());
            json.addProperty("eye_height", type.getDimensions().eyeHeight());
            json.addProperty("fixed_size", type.getDimensions().fixed());
            json.addProperty("category", type.getCategory().getName());
            json.addProperty("tracking_range", type.clientTrackingRange());
            json.addProperty("update_interval", type.updateInterval());
            json.addProperty("track_deltas", type.trackDeltas());
            json.addProperty("fire_immune", type.fireImmune());
            json.addProperty("can_serialize", type.canSerialize());
            json.addProperty("can_summon", type.canSummon());
            json.addProperty("spawn_far_from_player", type.canSpawnFarFromPlayer());
            json.addProperty("allowed_in_peaceful", type.isAllowedInPeaceful());
            json.addProperty("only_op_can_set_nbt", type.onlyOpCanSetNbt());
            entities.add(BuiltInRegistries.ENTITY_TYPE.getKey(type).toString(), json);
        }
        return entities;
    }
}
