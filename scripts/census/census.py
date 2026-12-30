"""Counts the blocks, block entities and biomes of whole worlds, ours against vanilla's.

    python -I scripts/census/census.py --vanilla WORLD... --ours WORLD... [--places a,b] [--types a,b]

WORLD is the `world` folder left by generate.py. Features of neighbouring chunks run in the
order the chunks are asked for, so two vanilla worlds of one seed already differ: give several,
generated in different orders. A type is listed when one of ours is outside the range of
vanilla's. `--types` adds a table of those types by place. The output is Markdown.

A chunk is counted when it and its eight neighbours are decorated in every world. Chunks which
a structure reaches in vanilla's worlds and which none of ours has anywhere are left out.
"""
import argparse, gzip, os, struct, sys, zlib
from collections import Counter

# Name, block of the centre, side in chunks: found with `/locate biome` for the seed.
SEED = 7531
PLACES = [
    ("lush1", -512, -96, 24), ("lush2", 5936, 5968, 24), ("lush3", -6416, 6416, 24),
    ("lush4", 5520, -5712, 24), ("lush5", -5808, -6128, 24),
    ("sulfur", -32, -672, 16), ("dripstone", -960, -192, 16), ("desert", -672, 64, 16),
    ("jungle", 96, 96, 16), ("snowy", -3008, 2016, 16), ("ocean", -352, -288, 16),
    ("plains", -224, 0, 16), ("forest", -480, 96, 16),
]
KINDS = ("block", "block entity", "biome (quarts)")


def chosen(names):
    """The places of this comma-separated list, or all of them."""
    if not names:
        return PLACES
    by_name = {place[0]: place for place in PLACES}
    unknown = set(names.split(",")) - set(by_name)
    if unknown:
        sys.exit("unknown places: %s (known: %s)" % (", ".join(sorted(unknown)), ", ".join(by_name)))
    return [by_name[name] for name in names.split(",")]


def square(x, z, side):
    cx, cz = (x >> 4) - side // 2, (z >> 4) - side // 2
    return [(i, j) for i in range(cx, cx + side) for j in range(cz, cz + side)]


def _nbt(b, i, tag):
    """The value of this type at `i`, and where it ends. What is not counted is skipped."""
    fixed = {1: ">b", 2: ">h", 3: ">i", 4: ">q", 5: ">f", 6: ">d"}
    if tag in fixed:
        return struct.unpack_from(fixed[tag], b, i)[0], i + struct.calcsize(fixed[tag])
    if tag == 8:
        end = i + 2 + struct.unpack_from(">H", b, i)[0]
        return b[i + 2:end].decode("utf-8", "replace"), end
    if tag in (7, 11, 12):
        n, i = struct.unpack_from(">i", b, i)[0], i + 4
        if tag == 12:
            return struct.unpack_from(">%dQ" % n, b, i), i + 8 * n
        return None, i + n * (1 if tag == 7 else 4)
    if tag == 9:
        inner, n = b[i], struct.unpack_from(">i", b, i + 1)[0]
        i, out = i + 5, []
        for _ in range(n):
            value, i = _nbt(b, i, inner)
            out.append(value)
        return out, i
    if tag == 10:
        out = {}
        while b[i]:
            inner = b[i]
            name, i = _nbt(b, i + 1, 8)
            out[name], i = _nbt(b, i, inner)
        return out, i + 1
    raise ValueError("NBT tag %d" % tag)


def chunks(world, wanted):
    """Yields (position, root) of each wanted Overworld chunk which the world has."""
    folder = os.path.join(world, "dimensions", "minecraft", "overworld", "region")
    regions = {}
    for x, z in wanted:
        regions.setdefault((x >> 5, z >> 5), []).append((x, z))
    for (rx, rz), here in regions.items():
        path = os.path.join(folder, "r.%d.%d.mca" % (rx, rz))
        if not os.path.exists(path):
            continue
        with open(path, "rb") as f:
            data = f.read()
        for x, z in here:
            if len(data) < 8192:
                break
            entry = struct.unpack_from(">I", data, 4 * ((x & 31) + 32 * (z & 31)))[0]
            start = (entry >> 8) * 4096
            if not start or start + 5 > len(data):
                continue
            length, kind = struct.unpack_from(">IB", data, start)
            body = data[start + 5:start + 4 + length]
            if kind & 128:
                with open(os.path.join(folder, "c.%d.%d.mcc" % (x, z)), "rb") as f:
                    body = f.read()
            kind &= 127
            if kind not in (1, 2, 3):
                sys.exit("%s: compression %d is not read (use deflate)" % (path, kind))
            body = zlib.decompress(body) if kind == 2 else gzip.decompress(body) if kind == 1 else body
            name_end = _nbt(body, 1, 8)[1]
            yield (x, z), _nbt(body, name_end, body[0])[0]


def around(x, z):
    return ((x + i, z + j) for i in (-1, 0, 1) for j in (-1, 0, 1))


# The statuses from `features` on: ours is `light` once its light is whole.
DECORATED = ("features", "initialize_light", "light", "spawn", "full")


def decorated(world, wanted):
    """The wanted chunks which are decorated, as their eight neighbours are."""
    near = {pos for chunk in wanted for pos in around(*chunk)}
    done = {pos for pos, root in chunks(world, near)
            if root.get("status", "").removeprefix("minecraft:") in DECORATED}
    return {chunk for chunk in wanted if all(pos in done for pos in around(*chunk))}


def paletted(container, size, least_bits):
    """The count of each palette entry of a paletted container."""
    palette, data = container["palette"], container.get("data")
    if len(palette) == 1 or data is None:
        return [(palette[0], size)]
    bits = max(least_bits, (len(palette) - 1).bit_length())
    per, mask = 64 // bits, (1 << bits) - 1
    out, whole = Counter(), size // per
    # Most longs of a section repeat: each is unpacked once.
    for word, times in Counter(data[:whole]).items():
        for k in range(per):
            out[(word >> (k * bits)) & mask] += times
    for k in range(size - whole * per):
        out[(data[whole] >> (k * bits)) & mask] += 1
    return [(palette[index], n) for index, n in out.items()]


def name_of(entry):
    """A palette entry is a name, alone or wrapped with its properties."""
    if not isinstance(entry, str):
        entry = entry.get("id") or entry.get("Name") or entry[""]
    return entry.removeprefix("minecraft:")


def count(root):
    """The blocks, block entities and biomes of a chunk."""
    found = (Counter(), Counter(), Counter())
    for section in root.get("sections", []):
        for kind, key, size, bits in ((0, "block_states", 4096, 4), (2, "biomes", 64, 1)):
            if key in section:
                for entry, n in paletted(section[key], size, bits):
                    found[kind][name_of(entry)] += n
    for entity in root.get("block_entities", []):
        found[1][name_of(entity.get("id", "?"))] += 1
    return found


def read(world, wanted):
    """The counts of the complete chunks, and the chunks each structure reaches."""
    done = decorated(world, wanted)
    counts, reach = {}, {}
    for pos, root in chunks(world, done):
        counts[pos] = count(root)
        for name, refs in root.get("structures", {}).get("References", {}).items():
            if refs:
                reach.setdefault(name_of(name), set()).add(pos)
    return counts, reach


def total(world, wanted, kind):
    out = Counter()
    for pos in wanted:
        out.update(world[pos][kind])
    return out


def span(values):
    low, high = min(values), max(values)
    return str(low) if low == high else "%d..%d" % (low, high)


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--vanilla", nargs="+", required=True, metavar="WORLD")
    parser.add_argument("--ours", nargs="+", required=True, metavar="WORLD")
    parser.add_argument("--places")
    parser.add_argument("--types")
    args = parser.parse_args()
    places = chosen(args.places)
    every = {pos for place in places for pos in square(*place[1:])}
    vanilla = [read(world, every) for world in args.vanilla]
    ours = [read(world, every) for world in args.ours]
    worlds = vanilla + ours
    complete = set.intersection(*(set(counts) for counts, _ in worlds))
    built = {name for _, reach in ours for name in reach}
    missing = {name for _, reach in vanilla for name in reach} - built
    masked = {pos for _, reach in vanilla for name in missing for pos in reach.get(name, ())}
    kept = complete - masked
    if not kept:
        sys.exit("no chunk is complete in every world")
    print("%d chunks asked, %d complete in every world, %d counted." %
          (len(every), len(complete), len(kept)))
    print("Structures which none of ours has, their chunks left out: %s." %
          (", ".join(sorted(missing)) or "none"))
    for kind, title in enumerate(KINDS):
        a = [total(counts, kept, kind) for counts, _ in vanilla]
        b = [total(counts, kept, kind) for counts, _ in ours]
        rows = []
        for name in set().union(*a, *b):
            left, right = [c[name] for c in a], [c[name] for c in b]
            gap = max(max(min(left) - n, n - max(left), 0) for n in right)
            if gap:
                # Against the spread of vanilla, with a floor for what is rare.
                score = gap / max(max(left) - min(left), max(left + right) ** 0.5)
                rows.append((score, name, span(left), span(right)))
        print("\n| %s outside vanilla's range | vanilla | ours | distance |\n|---|---|---|---|" % title)
        for score, name, left, right in sorted(rows, reverse=True):
            print("| `%s` | %s | %s | %.1f |" % (name, left, right, score))
    if not args.types:
        return
    # Many names are both a block's and a block entity's: a column for each.
    columns = []
    for name in args.types.split(","):
        found = [kind for kind in (0, 1)
                 if any(total(counts, kept, kind)[name] for counts, _ in worlds)]
        columns += [(name, kind) for kind in found or [0]]
    heads = ["`%s`%s" % (name, " (block entity)" if kind else "") for name, kind in columns]
    print("\nBy place, `vanilla / ours`:\n\n| place (chunks) | %s |\n%s" %
          (" | ".join(heads), "|---" * (len(columns) + 1) + "|"))
    for place in places + [("all", None)]:
        here = kept if place[0] == "all" else kept & set(square(*place[1:]))
        if not here:
            continue
        a = [[total(counts, here, kind) for kind in (0, 1)] for counts, _ in vanilla]
        b = [[total(counts, here, kind) for kind in (0, 1)] for counts, _ in ours]
        cells = ["%s / %s" % (span([c[kind][name] for c in a]), span([c[kind][name] for c in b]))
                 for name, kind in columns]
        print("| %s (%d) | %s |" % (place[0], len(here), " | ".join(cells)))


if __name__ == "__main__":
    main()
