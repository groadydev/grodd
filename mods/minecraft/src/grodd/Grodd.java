package grodd;

import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.net.DatagramPacket;
import java.net.DatagramSocket;
import java.net.InetAddress;
import java.util.HashMap;
import java.util.Map;
import java.util.concurrent.Executor;
import java.util.concurrent.atomic.AtomicBoolean;

/**
 * Tells Grodd's app on this PC how you are doing: health, night, whether a creeper
 * hisses next to you, and frames per second. It only reads the game.
 *
 * The same file runs on Fabric, Quilt, Forge and NeoForge, for Minecraft 1.7.10 and
 * later. They all have their own names for the same things, so it looks things up by
 * each of those names, in this order: the real one, Fabric's, Forge's since 1.17, and
 * Forge's before that. tools/minecraft.js checks them against every version.
 */
public final class Grodd implements Runnable {
    static final int PORT = 47326;
    static final String[] MINECRAFT = {"net.minecraft.class_310", "net.minecraft.client.Minecraft"};
    static final String[] CREEPER = {"net.minecraft.class_1548", "net.minecraft.world.entity.monster.Creeper",
        "net.minecraft.entity.monster.CreeperEntity", "net.minecraft.entity.monster.EntityCreeper"};
    static final String[] INSTANCE = {"getInstance", "method_1551", "m_91087_", "func_71410_x"};
    static final String[] PLAYER = {"player", "field_1724", "f_91074_", "field_71439_g"};
    static final String[] LEVEL = {"level", "field_1687", "f_91073_", "field_71441_e"};
    static final String[] FPS = {"fps", "field_1738", "f_91021_", "field_71470_ab"};
    static final String[] HEALTH = {"getHealth", "method_6032", "m_21223_", "func_110143_aJ"};
    static final String[] TIME = {"getOverworldClockTime", "getDayTime", "method_8532", "m_46468_", "func_72820_D"};
    static final String[] PLACE = {"dimension", "method_27983", "m_46472_", "func_234923_W_"};
    static final String[] ENTITIES = {"entitiesForRendering", "method_18112", "m_104735_", "func_217416_b"};
    static final String[] ENTITY_LIST = {"field_72996_f"};
    static final String[] DISTANCE = {"distanceTo", "method_5739", "m_20270_", "func_70032_d"};
    static final String[] SWELLING = {"getSwellDir", "method_7007", "m_32310_", "func_70832_p"};
    static final String[] TASK = {"func_152344_a"};

    private static final AtomicBoolean started = new AtomicBoolean();
    private final Map<String, Object> known = new HashMap<String, Object>();
    private volatile String now = "";
    private volatile boolean asked;
    private Class<?> creeper;
    private long hissed = Long.MIN_VALUE;

    /** Every loader ends up here, some of them more than once. */
    public static void start() {
        if (!started.compareAndSet(false, true)) return;
        Thread t = new Thread(new Grodd(), "Grodd");
        t.setDaemon(true);
        t.setPriority(Thread.MIN_PRIORITY);
        t.start();
    }

    @Override public void run() {
        Class<?> game = find(MINECRAFT);
        if (game == null) return; // a server
        creeper = find(CREEPER);
        DatagramSocket out = null;
        String last = "";
        long sent = 0;
        while (true) {
            try {
                Thread.sleep(100);
                Object minecraft = call(null, game, INSTANCE);
                if (minecraft == null) continue;
                if (!asked) { asked = true; ask(minecraft); } // it is read on the game's own thread
                String text = now;
                long time = System.nanoTime() / 1000000;
                if (text.isEmpty() || text.equals(last) && time - sent < 1000) continue;
                if (out == null) out = new DatagramSocket(0, InetAddress.getByAddress(new byte[] {127, 0, 0, 1}));
                byte[] data = text.getBytes("US-ASCII");
                out.send(new DatagramPacket(data, data.length, InetAddress.getByAddress(new byte[] {127, 0, 0, 1}), PORT));
                last = text;
                sent = time;
            } catch (InterruptedException e) {
                return;
            } catch (Throwable e) {
                // Whatever is wrong with one look, the game goes on.
                try { Thread.sleep(2000); } catch (InterruptedException stop) { return; }
            }
        }
    }

    private void ask(final Object minecraft) throws Exception {
        Runnable look = new Runnable() {
            @Override public void run() {
                try { now = look(minecraft); } catch (Throwable e) { now = ""; } finally { asked = false; }
            }
        };
        if (minecraft instanceof Executor) { ((Executor) minecraft).execute(look); return; }
        Method task = method(minecraft.getClass(), TASK, Runnable.class);
        if (task != null) task.invoke(minecraft, look);
    }

    String look(Object minecraft) throws Exception {
        Object player = get(minecraft, PLAYER), level = get(minecraft, LEVEL), fps = get(minecraft, FPS);
        String text = "grodd fps=" + (fps instanceof Integer ? fps : "-");
        if (player == null || level == null) return text; // in the menus
        Object health = call(player, player.getClass(), HEALTH), time = call(level, level.getClass(), TIME), place = call(level, level.getClass(), PLACE);
        float left = health instanceof Float ? (Float) health : 20;
        long hour = time instanceof Long ? ((Long) time % 24000 + 24000) % 24000 : 0;
        boolean night = hour >= 13000 && hour < 23000 && (place == null || String.valueOf(place).contains("overworld"));
        return text + " health=" + (int) Math.ceil(Math.max(0, Math.min(20, left))) + " dead=" + (left <= 0 ? 1 : 0)
            + " night=" + (night ? 1 : 0) + " creeper=" + (stillHissing(player, level) ? 1 : 0);
    }

    /** It takes little breaks, so it counts for a moment longer. */
    private boolean stillHissing(Object player, Object level) throws Exception {
        long time = System.nanoTime() / 1000000;
        if (hissing(player, level)) hissed = time + 700;
        return time < hissed;
    }

    /** Only one you can hear already, so it gives nothing away. */
    private boolean hissing(Object player, Object level) throws Exception {
        if (creeper == null) return false;
        Object all = call(level, level.getClass(), ENTITIES);
        if (all == null) all = get(level, ENTITY_LIST);
        if (!(all instanceof Iterable)) return false;
        for (Object e : (Iterable<?>) all) {
            if (!creeper.isInstance(e)) continue;
            Object swelling = call(e, e.getClass(), SWELLING);
            if (!(swelling instanceof Integer) || (Integer) swelling <= 0) continue;
            Method distance = method(player.getClass(), DISTANCE, (Class<?>) null);
            if (distance != null && (Float) distance.invoke(player, e) < 8) return true;
        }
        return false;
    }

    private static Class<?> find(String[] names) {
        for (String name : names) {
            try { return Class.forName(name, false, Grodd.class.getClassLoader()); } catch (Throwable e) { /* the next one */ }
        }
        return null;
    }

    private Object call(Object on, Class<?> type, String[] names) throws Exception {
        Method m = method(type, names);
        return m == null ? null : m.invoke(on);
    }

    private Object get(Object on, String[] names) throws Exception {
        String key = on.getClass().getName() + " " + names[0];
        if (!known.containsKey(key)) known.put(key, field(on.getClass(), names));
        Field f = (Field) known.get(key);
        return f == null ? null : f.get(on);
    }

    static Field field(Class<?> type, String[] names) {
        for (Class<?> c = type; c != null; c = c.getSuperclass()) for (String name : names) {
            try { Field f = c.getDeclaredField(name); f.setAccessible(true); return f; } catch (Throwable e) { /* the next one */ }
        }
        return null;
    }

    /** A null in the parameters stands for a class of the game's own. */
    private Method method(Class<?> type, String[] names, Class<?>... takes) {
        String key = type.getName() + " " + names[0] + "()";
        if (!known.containsKey(key)) known.put(key, search(type, names, takes));
        return (Method) known.get(key);
    }

    static Method search(Class<?> type, String[] names, Class<?>... takes) {
        for (Class<?> c = type; c != null; c = c.getSuperclass()) {
            Method[] all;
            try { all = c.getDeclaredMethods(); } catch (Throwable e) { continue; } // it mentions a class that is not there
            for (String name : names) for (Method m : all) {
                if (!m.getName().equals(name) || m.isBridge() || !fits(m.getParameterTypes(), takes) || m.getReturnType() == void.class) continue;
                try { m.setAccessible(true); return m; } catch (Throwable e) { /* the next one */ }
            }
        }
        for (Class<?> c = type; c != null; c = c.getSuperclass()) for (Class<?> i : c.getInterfaces()) {
            for (String name : names) for (Method m : i.getMethods()) {
                if (m.getName().equals(name) && fits(m.getParameterTypes(), takes) && !Modifier.isStatic(m.getModifiers())) return m;
            }
        }
        return null;
    }

    private static boolean fits(Class<?>[] has, Class<?>[] takes) {
        if (has.length != takes.length) return false;
        for (int i = 0; i < has.length; i++) if (takes[i] == null ? has[i].isPrimitive() : has[i] != takes[i]) return false;
        return true;
    }
}
