import java.io.IOException;
import java.lang.reflect.Field;
import java.lang.reflect.Modifier;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Map;
import java.util.TreeMap;
import net.minecraft.SharedConstants;
import net.minecraft.network.syncher.EntityDataSerializer;
import net.minecraft.network.syncher.EntityDataSerializers;
import net.minecraft.server.Bootstrap;

/**
 * Writes the number and the name of every serializer of entity data:
 * {@code crates/blazerod-protocol/src/play/entity/serializers.txt}. No server is started. From an
 * empty folder, with the jars which {@code cargo xtask vanilla} left in {@code .ref} on the class
 * path:
 *
 * <pre>java -cp &lt;jars&gt; &lt;checkout&gt;/xtask/java/EntitySerializers.java serializers.txt</pre>
 */
public class EntitySerializers {
    public static void main(String[] args) throws IOException, IllegalAccessException {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        Map<Integer, String> numbered = new TreeMap<>();
        for (Field field : EntityDataSerializers.class.getDeclaredFields()) {
            boolean shared = Modifier.isStatic(field.getModifiers());
            if (shared && EntityDataSerializer.class.isAssignableFrom(field.getType())) {
                field.setAccessible(true);
                var serializer = (EntityDataSerializer<?>) field.get(null);
                int number = EntityDataSerializers.getSerializedId(serializer);
                if (number >= 0) {
                    numbered.put(number, field.getName());
                }
            }
        }
        StringBuilder lines = new StringBuilder();
        numbered.forEach((number, name) -> lines.append(number).append(' ').append(name).append('\n'));
        Files.writeString(Path.of(args[0]), lines);
    }
}
