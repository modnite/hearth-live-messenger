"""Hand-drawn vector versions of the Hearth UI art.

Every SVG keeps the old PNG's 1x pixel size as its viewBox, so code that lays art
out by pixel keeps working. Run: python3 tools/svgart/make.py [name ...]
Output: src/HearthLiveMessenger.App/Assets/svg/<name>.svg
"""
import os, sys
HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.normpath(os.path.join(HERE, '../../src/HearthLiveMessenger.App/Assets/svg'))
ART = {}

def art(name, w, h):
    def deco(fn):
        ART[name] = (w, h, fn)
        return fn
    return deco

_ids = [0]
def uid(p='g'):
    _ids[0] += 1
    return f'{p}{_ids[0]}'

def lin(stops, x1=0, y1=0, x2=0, y2=1, units=None, id=None):
    """linearGradient; stops = [(offset, color[, opacity])]. Returns (id, xml)."""
    id = id or uid('l')
    u = f' gradientUnits="{units}"' if units else ''
    s = ''.join(f'<stop offset="{o}" stop-color="{c}"' + (f' stop-opacity="{a[0]}"' if a else '') + '/>'
                for o, c, *a in stops)
    return id, f'<linearGradient id="{id}" x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}"{u}>{s}</linearGradient>'

def rad(stops, cx=.5, cy=.5, r=.5, fx=None, fy=None, units=None, transform=None, id=None):
    id = id or uid('r')
    u = f' gradientUnits="{units}"' if units else ''
    f = (f' fx="{fx}"' if fx is not None else '') + (f' fy="{fy}"' if fy is not None else '')
    t = f' gradientTransform="{transform}"' if transform else ''
    s = ''.join(f'<stop offset="{o}" stop-color="{c}"' + (f' stop-opacity="{a[0]}"' if a else '') + '/>'
                for o, c, *a in stops)
    return id, f'<radialGradient id="{id}" cx="{cx}" cy="{cy}" r="{r}"{f}{u}{t}>{s}</radialGradient>'

def svg(w, h, defs, body):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">'
            + (f'<defs>{"".join(defs)}</defs>' if defs else '') + body + '</svg>\n')

def rr(x, y, w, h, r, fill='none', stroke=None, sw=1, extra=''):
    s = f' stroke="{stroke}" stroke-width="{sw}"' if stroke else ''
    return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}"{s} fill="{fill}"{extra}/>'


# ---- text as outlines (Selawik, the open Segoe UI stand-in the clients ship) ----
FONTS = os.path.normpath(os.path.join(HERE, '../../linux/HearthLiveMessenger.Linux/Assets/fonts'))
_fonts = {}

def _font(name):
    if name not in _fonts:
        from fontTools.ttLib import TTFont
        _fonts[name] = TTFont(os.path.join(FONTS, name + '.ttf'))
    return _fonts[name]

def text_width(s, size, font='selawk'):
    f = _font(font)
    cmap, hmtx, upm = f.getBestCmap(), f['hmtx'], f['head'].unitsPerEm
    return sum(hmtx[cmap[ord(ch)]][0] for ch in s) * size / upm

def text(s, x, baseline, size, fill='#000', font='selawk', opacity=None, anchor='start'):
    """The string drawn as glyph outlines, so it looks the same everywhere with no font lookup."""
    from fontTools.pens.svgPathPen import SVGPathPen
    from fontTools.pens.transformPen import TransformPen
    f = _font(font)
    cmap, hmtx, gs, upm = f.getBestCmap(), f['hmtx'], f.getGlyphSet(), f['head'].unitsPerEm
    k = size / upm
    if anchor == 'middle':
        x -= text_width(s, size, font) / 2
    elif anchor == 'end':
        x -= text_width(s, size, font)
    pen = SVGPathPen(gs, ntos=lambda v: ('%.2f' % v).rstrip('0').rstrip('.'))
    cx = x
    for ch in s:
        g = cmap[ord(ch)]
        gs[g].draw(TransformPen(pen, (k, 0, 0, -k, cx, baseline)))
        cx += hmtx[g][0] * k
    o = f' fill-opacity="{opacity}"' if opacity is not None else ''
    return f'<path d="{pen.getCommands()}" fill="{fill}"{o}/>'
