"""Builds app/src/main/res/raw/emoji_groups.txt from Unicode's emoji-test.txt.

Usage: python3 tools/emoji/make_groups.py emoji-test.txt
Get the file from https://unicode.org/Public/emoji/latest/emoji-test.txt.

Output: one "@<group>" line per Unicode emoji group, in Unicode's order, followed by
"<emoji>\t<name>" lines in Unicode's order. Only fully-qualified emoji are kept. The Component
group (bare skin tones and hair) and skin-tone variants are left out, as keyboards do.
"""
import sys

TONES = {chr(c) for c in range(0x1F3FB, 0x1F400)}

def main(src, dst):
    out, version, group = [], "", None
    for line in open(src, encoding="utf-8"):
        line = line.rstrip("\n")
        if line.startswith("# Version:"):
            version = line.split(":", 1)[1].strip()
        elif line.startswith("# group:"):
            group = line.split(":", 1)[1].strip()
            if group != "Component":
                out.append("@" + group)
        elif line and not line.startswith("#") and group != "Component":
            fields, _, comment = line.partition("#")
            if "; fully-qualified" not in fields:
                continue
            emoji, _, rest = comment.strip().partition(" ")
            name = rest.split(" ", 1)[1] if " " in rest else rest  # drop the "E15.0" age
            if any(ch in TONES for ch in emoji):
                continue
            out.append(f"{emoji}\t{name}")
    with open(dst, "w", encoding="utf-8") as f:
        f.write(f"# Unicode emoji {version}, from emoji-test.txt by tools/emoji/make_groups.py\n")
        f.write("\n".join(out) + "\n")

if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2] if len(sys.argv) > 2 else "app/src/main/res/raw/emoji_groups.txt")
