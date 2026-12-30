import java.nio.file.*;
import java.util.*;
import net.minecraft.SharedConstants;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.server.Bootstrap;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.entity.BlockEntityType;

/**
 * Writes which blocks vanilla gives which block entity:
 * {@code crates/blazerod-game/src/block_entity/vanilla.txt}. No server is started. With the jars
 * which {@code cargo xtask vanilla} left in {@code .ref} on the class path:
 *
 * <pre>java -cp &lt;jars&gt; &lt;checkout&gt;/xtask/java/BlockEntities.java vanilla.txt</pre>
 */
public class BlockEntities {
    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        List<String> lines = new ArrayList<>();
        lines.add("# The blocks of each block entity of vanilla 26.4.1: see xtask/java/BlockEntities.java.");
        for (BlockEntityType<?> type: BuiltInRegistries.BLOCK_ENTITY_TYPE) {
            StringJoiner line = new StringJoiner(" ");
            line.add(BuiltInRegistries.BLOCK_ENTITY_TYPE.getKey(type).getPath());
            for (Block block: BuiltInRegistries.BLOCK) {
                if (type.isValid(block.defaultBlockState())) {
                    line.add(BuiltInRegistries.BLOCK.getKey(block).getPath());
                }
            }
            lines.add(line.toString());
        }
        Files.write(Path.of(args[0]), lines);
    }
}
