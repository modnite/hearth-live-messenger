#!/usr/bin/env python3
"""Hand-drawn vector versions of the Hearth UI art.

Every SVG keeps the old PNG's 1x pixel size as its viewBox, so code that lays art
out by pixel keeps working. Run: python3 tools/svgart/make.py [name ...]
Output: src/HearthLiveMessenger.App/Assets/svg/<name>.svg
"""
import os, sys
from svglib import ART, OUT, _ids
import signin, avatar, plates, chat, emoticons  # noqa: F401  each module registers its drawings with @art

if __name__ == '__main__':
    want = sys.argv[1:] or sorted(ART)
    for n in want:
        w, h, fn = ART[n]
        _ids[0] = 0
        path = os.path.join(OUT, n + '.svg')
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, 'w') as f:
            f.write(fn(w, h))
        print('wrote', n)
