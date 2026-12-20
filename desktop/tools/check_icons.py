"""Fails unless every Windows exe given carries the Hearth icon (an icon group plus its images) and version info."""
import sys
import pefile

bad = False
for path in sys.argv[1:]:
    pe = pefile.PE(path, fast_load=True)
    pe.parse_data_directories(directories=[pefile.DIRECTORY_ENTRY["IMAGE_DIRECTORY_ENTRY_RESOURCE"]])
    res = getattr(pe, "DIRECTORY_ENTRY_RESOURCE", None)
    kinds = {e.id: e for e in res.entries} if res else {}
    icons = len(kinds[3].directory.entries) if 3 in kinds else 0
    ok = 14 in kinds and icons >= 5 and 16 in kinds
    print(f"{'ok ' if ok else 'BAD'} {path}: icon group={14 in kinds} icon images={icons} version={16 in kinds}")
    bad |= not ok
sys.exit(1 if bad else 0)
