"""Generates the chunks of the census (census.py) in a new world of one of the servers.

    python -I scripts/census/generate.py vanilla --work DIR [--order forward|reverse|random|player]
    python -I scripts/census/generate.py ours --work DIR --server target/release/blazerod

    --work DIR     a new or empty folder; the world is DIR/world, the output DIR/out.log
    --ref DIR      holds server.jar, generated/reports/packets.json (`cargo xtask vanilla`)
                   and vanilla/eula.txt. Default: .ref of the main checkout
    --places a,b   only these places (default: all)
    --pieces N     side of the squares of chunks forced at once (vanilla, default 12)
    --port N       default 25631; 25565, 25575 and a port in use are refused
    --java PATH    default `java`

The Minecraft EULA is yours to accept: without eula=true in <ref>/vanilla/eula.txt nothing
starts. That file is copied, never written. Both servers run offline on 127.0.0.1, and ask
nothing of Mojang's services. Ours is moved over the places with an offline spectator, having
no `/forceload`; `--order player` does the same to vanilla.
"""
import argparse, json, os, random, shutil, socket, struct, subprocess, sys, threading, time
import zipfile, zlib

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from census import SEED, chosen, decorated, square

# Beyond this without a new chunk, a place is given up.
PATIENCE = 300


def varint(n):
    out = b""
    while n > 127:
        out, n = out + bytes([n & 127 | 128]), n >> 7
    return out + bytes([n])


def read_varint(data, i=0):
    n = shift = 0
    while True:
        byte = data[i]
        n |= (byte & 127) << shift
        i, shift = i + 1, shift + 7
        if byte < 128:
            return n, i


def stay(port, protocol, ids):
    """An offline client which only stays connected, so that the chunks around it are loaded.
    It is moved from the server's console."""
    sock = socket.create_connection(("127.0.0.1", port))
    stream = sock.makefile("rb")
    compression = threshold = None
    state = "login"

    def send(name, body=b""):
        data = varint(ids[state]["serverbound"]["minecraft:" + name]["protocol_id"]) + body
        if compression is not None:
            small = len(data) < compression
            data = b"\0" + data if small else varint(len(data)) + zlib.compress(data)
        sock.sendall(varint(len(data)) + data)

    def receive():
        length = shift = 0
        while True:
            byte = stream.read(1)
            if not byte:
                raise ConnectionError("closed by the server")
            length |= (byte[0] & 127) << shift
            shift += 7
            if byte[0] < 128:
                break
        data = stream.read(length)
        if compression is not None:
            size, i = read_varint(data)
            data = zlib.decompress(data[i:]) if size else data[i:]
        number, i = read_varint(data)
        names = ids[state]["clientbound"]
        name = next((n for n, p in names.items() if p["protocol_id"] == number), "")
        return name.removeprefix("minecraft:"), data[i:]

    def string(s):
        return varint(len(s)) + s.encode()

    # The handshake has one packet, number 0: the address, then the intent to log in.
    hello = b"\0" + varint(protocol) + string("127.0.0.1") + struct.pack(">H", port) + varint(2)
    sock.sendall(varint(len(hello)) + hello)
    send("hello", string("Census") + bytes(16))
    while True:
        name, body = receive()
        if name == "setup_compression":
            threshold = read_varint(body)[0]
        elif name == "login_disconnect":
            raise ConnectionError("refused: %r" % body)
        elif name == "login_finished":
            break
    send("login_acknowledged")
    # Ours compresses only from here on, as vanilla reads a client which does too.
    compression, state = threshold, "configuration"
    # Language, view distance, chat, colors, skin, main hand, filtering, listing, particles.
    send("client_information", string("en_us") + bytes([20, 0, 1, 127, 1, 0, 1, 0]))
    while state == "configuration":
        name, body = receive()
        if name in ("keep_alive", "select_known_packs"):
            send(name, body)
        elif name == "ping":
            send("pong", body)
        elif name == "finish_configuration":
            send("finish_configuration")
            state = "play"
    loaded = False
    while True:
        name, body = receive()
        if name == "keep_alive":
            send("keep_alive", body)
        elif name == "ping":
            send("pong", body)
        elif name == "chunk_batch_finished":
            send("chunk_batch_received", struct.pack(">f", 64.0))
        elif name == "player_position":
            # Accepted with the position and the rotation of the packet.
            number, i = read_varint(body)
            send("accept_teleportation", varint(number) + body[i:i + 24] + body[i + 48:i + 56])
            if not loaded:
                send("player_loaded")
                loaded = True


def stay_until_the_stop(*args):
    try:
        stay(*args)
    except OSError:
        pass  # The server has closed the connection; a lost chunk shows as a wait without end.


def accepted(path):
    """Whether the user has accepted the EULA in this file. The last value of the key wins."""
    values = []
    if os.path.isfile(path):
        with open(path, encoding="utf-8", errors="replace") as f:
            values = [line.split("=", 1) for line in f if "=" in line]
    found = [value.strip().lower() for key, value in values if key.strip() == "eula"]
    return bool(found) and found[-1] == "true"


def refuse_port(port):
    """Stops if a server could be on this port: the usual ones, or one something listens on."""
    if port in (25565, 25575):
        sys.exit("port %d is that of a server or its RCON by default: choose another" % port)
    for address in ("127.0.0.1", "0.0.0.0"):
        with socket.socket() as probe:
            # Without it, Windows lets an address be bound beside another on the same port.
            if hasattr(socket, "SO_EXCLUSIVEADDRUSE"):
                probe.setsockopt(socket.SOL_SOCKET, socket.SO_EXCLUSIVEADDRUSE, 1)
            else:
                # A port whose last connections are still closing is free.
                probe.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
            try:
                probe.bind((address, port))
            except (OSError, OverflowError):
                sys.exit("port %d cannot be used: choose another" % port)


def main_checkout():
    git = ["git", "-C", os.path.dirname(os.path.abspath(__file__))]
    common = subprocess.run(git + ["rev-parse", "--path-format=absolute", "--git-common-dir"],
                            capture_output=True, text=True).stdout.strip()
    return os.path.dirname(common)


class Server:
    def __init__(self, command, work, env, ready):
        self.log = os.path.join(work, "out.log")
        with open(self.log, "wb") as log:
            self.process = subprocess.Popen(command, cwd=work, env=env, stdin=subprocess.PIPE,
                                            stdout=log, stderr=subprocess.STDOUT)
        try:
            while True:
                with open(self.log, "rb") as f:
                    if ready in f.read():
                        break
                self.alive()
                time.sleep(1)
        except BaseException:
            self.stop()
            raise

    def alive(self):
        if self.process.poll() is not None:
            sys.exit("the server has stopped, see " + self.log)

    def say(self, line):
        self.alive()
        self.process.stdin.write((line + "\n").encode())
        self.process.stdin.flush()
        time.sleep(0.5)

    def stop(self):
        try:
            if self.process.poll() is None:
                self.say("stop")
                self.process.wait(PATIENCE)
        finally:
            if self.process.poll() is None:
                self.process.kill()

    def wait_for(self, name, world, wanted):
        """Until the wanted chunks are stored, decorated with their neighbours."""
        started = progress = time.time()
        best = 0
        while True:
            time.sleep(3)
            self.say("save-all flush")
            time.sleep(2)
            try:
                done = len(decorated(world, wanted))
            except (OSError, ValueError, IndexError, KeyError, struct.error, zlib.error):
                done = 0  # A file caught in the middle of a write.
            if done == len(wanted):
                break
            if done > best:
                best, progress = done, time.time()
            elif time.time() - progress > PATIENCE:
                sys.exit("%s: %d of %d chunks, and no more of them" % (name, done, len(wanted)))
        print("%s: %d chunks in %d s" % (name, len(wanted), time.time() - started), flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("which", choices=("vanilla", "ours"))
    parser.add_argument("--work", required=True)
    parser.add_argument("--server")
    parser.add_argument("--ref")
    parser.add_argument("--places")
    parser.add_argument("--order", default="forward",
                        choices=("forward", "reverse", "random", "player"))
    parser.add_argument("--pieces", type=int, default=12, choices=range(1, 17), metavar="1..16")
    parser.add_argument("--port", type=int, default=25631)
    parser.add_argument("--java", default="java")
    args = parser.parse_args()
    ours = args.which == "ours"
    if ours and not args.server:
        parser.error("ours needs --server")
    refuse_port(args.port)
    places = chosen(args.places)
    ref = os.path.abspath(args.ref or os.path.join(main_checkout(), ".ref"))
    eula = os.path.join(ref, "vanilla", "eula.txt")
    if not accepted(eula):
        sys.exit("no accepted EULA: %s does not say eula=true" % eula)
    with zipfile.ZipFile(os.path.join(ref, "server.jar")) as jar:
        protocol = json.loads(jar.read("version.json"))["protocol_version"]
    with open(os.path.join(ref, "generated", "reports", "packets.json")) as f:
        ids = json.load(f)
    work = os.path.abspath(args.work)
    os.makedirs(work, exist_ok=True)
    if os.listdir(work):
        sys.exit(work + " is not empty")
    shutil.copy(eula, work)
    player = ours or args.order == "player"
    settings = {
        "online-mode": "false", "enforce-secure-profile": "false", "white-list": "false",
        "server-ip": "127.0.0.1", "server-port": args.port, "level-seed": SEED,
        "level-type": "normal", "difficulty": "peaceful", "gamemode": "spectator",
        "view-distance": 20 if player else 2, "simulation-distance": 5 if player else 2,
        "pause-when-empty-seconds": -1, "max-tick-time": -1,
    }
    if ours:
        settings["experimental-noise-terrain"] = "true"
    with open(os.path.join(work, "server.properties"), "w") as f:
        f.writelines("%s=%s\n" % item for item in settings.items())
    env = dict(os.environ, BLAZEROD_TEST_DISCOVERY_URL="")
    if ours:
        command, ready = [os.path.abspath(args.server)], b"Server started"
    else:
        # The only names this JVM resolves, and where it looks for Mojang's services.
        with open(os.path.join(work, "hosts"), "w") as f:
            f.write("127.0.0.1 localhost\n::1 localhost\n")
        command = [args.java, "-Xmx4G", "-Dminecraft.api.discovery.host=http://127.0.0.1:1",
                   "-Djdk.net.hosts.file=hosts", "-jar", os.path.join(ref, "server.jar"), "nogui"]
        ready = b"Done ("
    server = Server(command, work, env, ready)
    try:
        # Nothing changes blocks at random after the generation.
        server.say("gamerule random_tick_speed 0")
        if not ours:
            server.say("gamerule spawn_mobs false")
        if player:
            threading.Thread(target=stay_until_the_stop, args=(args.port, protocol, ids), daemon=True).start()
            time.sleep(5)
        if args.order == "reverse":
            places = places[::-1]
        world = os.path.join(work, "world")
        for name, x, z, side in places:
            wanted = square(x, z, side)
            low_x, low_z = wanted[0]
            if player:
                middle = ((low_x + side // 2) * 16, (low_z + side // 2) * 16)
                server.say("tp Census %d 200 %d" % middle)
            else:
                pieces = [(i, j) for i in range(low_x, low_x + side, args.pieces)
                          for j in range(low_z, low_z + side, args.pieces)]
                if args.order == "reverse":
                    pieces.reverse()
                elif args.order == "random":
                    random.shuffle(pieces)
                for i, j in pieces:
                    far_i = min(i + args.pieces, low_x + side) - 1
                    far_j = min(j + args.pieces, low_z + side) - 1
                    server.say("forceload add %d %d %d %d" % (i * 16, j * 16, far_i * 16, far_j * 16))
            server.wait_for(name, world, wanted)
            if not player:
                server.say("forceload remove all")
    finally:
        server.stop()


if __name__ == "__main__":
    main()
