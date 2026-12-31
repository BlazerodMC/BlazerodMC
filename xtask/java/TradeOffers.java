import java.io.PrintWriter;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.stream.LongStream;
import net.minecraft.SharedConstants;
import net.minecraft.commands.Commands;
import net.minecraft.core.Holder;
import net.minecraft.core.HolderSet;
import net.minecraft.core.LayeredRegistryAccess;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.registries.Registries;
import net.minecraft.nbt.NbtOps;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.RegistryLayer;
import net.minecraft.server.WorldLoader;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.packs.repository.ServerPacksSource;
import net.minecraft.server.permissions.PermissionSet;
import net.minecraft.util.RandomSource;
import net.minecraft.util.Unit;
import net.minecraft.util.Util;
import net.minecraft.util.context.ContextMap;
import net.minecraft.world.RandomSequence;
import net.minecraft.world.entity.npc.villager.AbstractVillager;
import net.minecraft.world.item.trading.MerchantOffers;
import net.minecraft.world.item.trading.TradeSet;
import net.minecraft.world.item.trading.VillagerTrade;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.WorldDataConfiguration;
import net.minecraft.world.level.storage.loot.LootContext;
import net.minecraft.world.level.storage.loot.LootParams;
import net.minecraft.world.level.storage.loot.parameters.LootContextParams;
import net.minecraft.world.level.storage.loot.predicates.AnyOfCondition;
import net.minecraft.world.level.storage.loot.predicates.LootItemCondition;

/**
 * The offers which vanilla draws for each level of each profession, for
 * `crates/blazerod-game/src/loot/trade/vectors.txt`: a line a set, variant and seed. Run by hand
 * with the server jar and its libraries on the class path:
 *
 * <pre>java -cp ... TradeOffers.java .ref/generated/data vectors.txt</pre>
 */
public class TradeOffers {
    static final String[] VARIANTS = {"desert", "jungle", "plains", "savanna", "snow", "swamp", "taiga"};
    static final long[] SEEDS = {1L, 2L, 3L, -4981235001L};
    /** A profession, a level, a variant and the further seeds which meet the trades the others miss. */
    static final String[] MORE = {
        "armorer 1 plains 5",
        "armorer 3 plains 4 6",
        "butcher 1 plains 5",
        "cartographer 4 jungle 5",
        "cartographer 4 savanna 6",
        "farmer 1 plains 6",
        "mason 3 plains 4",
        "mason 4 plains 5 6 7 8 9 10 11 12 14 15 17 18 22 24 25 27 28 33 36 43 51 59",
        "shepherd 1 plains 4 6",
        "shepherd 2 plains 4 5 6 7 8 9 10 11 12 13 17 18 20 21 22 23 24 27 28 30 31 32 56",
        "shepherd 3 plains 4 5 6 7 8 9 10 14 15 23 26 48",
        "shepherd 4 plains 4 5 6 7 8 9 10 11 15 16 21",
        "toolsmith 1 plains 4",
        "toolsmith 3 plains 7"
    };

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
        RegistryAccess access = layers.compositeAccess();

        Field unsafeField = sun.misc.Unsafe.class.getDeclaredField("theUnsafe");
        unsafeField.setAccessible(true);
        var unsafe = (sun.misc.Unsafe) unsafeField.get(null);
        var level = (ServerLevel) unsafe.allocateInstance(ServerLevel.class);
        set(Level.class, level, "registryAccess", access);

        var constructor = LootContext.class.getDeclaredConstructors()[0];
        constructor.setAccessible(true);
        var given = ContextMap.builder().set(LootContextParams.ADDITIONAL_COST_COMPONENT_ALLOWED, Unit.INSTANCE);
        var params = new LootParams(level, given.build(), Map.of(), 0.0F);
        Method draw = AbstractVillager.class.getDeclaredMethod(
            "addOffersFromItemListingsWithoutDuplicates",
            LootContext.class, MerchantOffers.class, HolderSet.class, int.class);
        draw.setAccessible(true);
        Field predicate = VillagerTrade.class.getDeclaredField("merchantPredicate");
        predicate.setAccessible(true);
        Holder<LootItemCondition> never = Holder.direct(AnyOfCondition.anyOf().build());

        var sets = access.lookupOrThrow(Registries.TRADE_SET);
        try (var out = new PrintWriter(Files.newBufferedWriter(Path.of(args[1]), StandardCharsets.UTF_8))) {
            for (var profession : BuiltInRegistries.VILLAGER_PROFESSION) {
                String job = BuiltInRegistries.VILLAGER_PROFESSION.getKey(profession).getPath();
                for (int rank = 1; rank <= 5; rank++) {
                    var key = profession.getTrades(rank);
                    if (key == null) {
                        continue;
                    }
                    TradeSet set = sets.getOrThrow(key).value();
                    boolean looks = job.equals("fisherman") && rank == 5 || job.equals("cartographer") && rank == 4;
                    for (String variant : looks ? VARIANTS : new String[] {"plains"}) {
                        for (long seed : seeds(job, rank, variant)) {
                            List<Holder<VillagerTrade>> trades = new ArrayList<>();
                            List<Object> before = new ArrayList<>();
                            set.trades().forEach(trades::add);
                            for (var trade : trades) {
                                before.add(predicate.get(trade.value()));
                                String name = trade.unwrapKey().orElseThrow().identifier().getPath();
                                String json = Files.readString(Path.of(args[0], "minecraft/villager_trade", name + ".json"));
                                // Only the choice of the variant is this program's: no entity is made.
                                // The explorer maps are left out, as the server leaves them out.
                                boolean map = json.contains("exploration_map");
                                if (map || json.contains("merchant_predicate") && !json.contains("\"minecraft:" + variant + "\"")) {
                                    predicate.set(trade.value(), Optional.of(never));
                                } else if (json.contains("merchant_predicate")) {
                                    predicate.set(trade.value(), Optional.empty());
                                }
                            }
                            RandomSource random = new RandomSequence(seed, set.randomSequence().orElseThrow()).random();
                            var context = (LootContext) constructor.newInstance(params, random, access);
                            var offers = new MerchantOffers();
                            draw.invoke(null, context, offers, set.trades(), set.calculateNumberOfTrades(context));
                            var saved = MerchantOffers.CODEC
                                .encodeStart(access.createSerializationContext(NbtOps.INSTANCE), offers)
                                .getOrThrow();
                            out.print(job + " " + rank + " " + variant + " " + seed + " " + saved + "\n");
                            for (int i = 0; i < trades.size(); i++) {
                                predicate.set(trades.get(i).value(), before.get(i));
                            }
                        }
                    }
                }
            }
        }
        System.exit(0);
    }

    static long[] seeds(String job, int rank, String variant) {
        var seeds = LongStream.of(SEEDS);
        for (String more : MORE) {
            String[] parts = more.split(" ");
            if (parts[0].equals(job) && Integer.parseInt(parts[1]) == rank && parts[2].equals(variant)) {
                seeds = LongStream.concat(seeds, Arrays.stream(parts).skip(3).mapToLong(Long::parseLong));
            }
        }
        return seeds.toArray();
    }

    static void set(Class<?> type, Object target, String name, Object value) throws Exception {
        Field field = type.getDeclaredField(name);
        field.setAccessible(true);
        field.set(target, value);
    }
}
