import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import net.minecraft.world.level.levelgen.WorldgenRandom;

/**
 * Writes which chunks {@code WorldgenRandom.seedSlimeChunk} chooses, for a square around the
 * origin and four far ones in eight worlds:
 * {@code crates/blazerod-game/src/game/spawning/slime/chunks.txt}. No server is started. From an
 * empty folder, with the jars which {@code cargo xtask vanilla} left in {@code .ref} on the class
 * path:
 *
 * <pre>java -cp &lt;jars&gt; &lt;checkout&gt;/xtask/java/SlimeChunks.java chunks.txt</pre>
 */
public class SlimeChunks {
    public static void main(String[] args) throws IOException {
        long[] seeds = {0L, 1L, -1L, 1234567890123L, -7046029254386353131L, 2147483648L,
            Long.MAX_VALUE, Long.MIN_VALUE};
        int[][] corners = {{-32, -32}, {-1875000, -1875000}, {1874936, 1874936},
            {-1875000, 1874936}, {46000, -46000}};
        StringBuilder lines = new StringBuilder(
            "# Which chunks WorldgenRandom.seedSlimeChunk of vanilla 26.4.1 chooses (one in ten,"
                + " salt 987234911), asked of\n"
                + "# its own class. A line: the seed, then squares of chunks as x,z,side and a row"
                + " of bits for each z.\n");
        for (long seed : seeds) {
            lines.append(seed);
            for (int[] corner : corners) {
                int side = corner[0] == -32 ? 64 : 16;
                lines.append(' ').append(corner[0]).append(',').append(corner[1]).append(',')
                    .append(side).append(',');
                for (int dz = 0; dz < side; dz++) {
                    long row = 0;
                    for (int dx = 0; dx < side; dx++) {
                        boolean slime = WorldgenRandom
                            .seedSlimeChunk(corner[0] + dx, corner[1] + dz, seed, 987234911L)
                            .nextInt(10) == 0;
                        if (slime) {
                            row |= 1L << dx;
                        }
                    }
                    lines.append(String.format("%0" + side / 4 + "x", row));
                }
            }
            lines.append('\n');
        }
        Files.writeString(Path.of(args[0]), lines);
    }
}
