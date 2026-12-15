"""The conversation window: the blue strip, its tail, and the formatting toolbar."""
from svglib import art, lin, rad, svg, rr, text, uid
from plates import menu_icon, menu_arrow

STRIP = [(0, '#c3e7f9'), (.034, '#8dd2f3'), (.067, '#84cff2'), (.1, '#76c9f0'), (.134, '#68c4ef'), (.2, '#61c1ee'),
         (.34, '#52bbec'), (.5, '#45b6eb'), (.533, '#43b5eb'), (.534, '#39abe1'), (.7, '#3aade4'), (.9, '#3cb2e9'), (1, '#3cb2ea')]

def strip_bg(defs, w, h=30):
    g = lin(STRIP, 0, 0, 0, h, units='userSpaceOnUse')
    defs.append(g[1])
    return f'<rect width="{w}" height="{h}" fill="url(#{g[0]})"/>'

def chevron(x, color='#ffffff', y=13):
    return f'<path d="M{x + .4} {y + .4} L{x + 3.2} {y + 2.9} L{x + .4} {y + 5.4}" fill="none" stroke="{color}" stroke-width="1.4"/>'

LABELS = [('Photos', 14), ('Files', 76), ('Video', 123), ('Call', 178), ('Games', 222), ('Activities', 282), ('Invite', 356)]

def strip(enabled):
    def draw(w, h):
        d = []
        b = strip_bg(d, w)
        for label, x in LABELS:
            b += text(label, x - .8, 20, 12, '#ffffff', opacity=None if label in enabled else .5)
        b += chevron(406)
        return svg(w, h, d, b)
    return draw

art('im-strip-left', 410, 30)(strip({'Files', 'Invite'}))
art('im-strip-left-phone', 410, 30)(strip({'Files', 'Call', 'Invite'}))

@art('im-strip-tail', 59, 30)
def strip_tail(w, h):
    d = []
    b = strip_bg(d, w) + chevron(0)
    b += f'<g transform="translate(20.5 8.5)">{menu_icon(d, 0, 0)}</g>'
    b += menu_arrow(41, 14, '#ffffff')
    b += '<rect x="58" width="1" height="30" fill="#ffffff" fill-opacity=".45"/>'
    return svg(w, h, d, b)

# ---- the formatting toolbar ----
import os as _os
SERIF_B = _os.path.join(_os.path.dirname(_os.path.abspath(__file__)), 'fonts', 'serifb')  # Liberation Serif Bold (OFL)

FACE = {
    'yellow': ([(0, '#fffbb0'), (.35, '#fde84a'), (.75, '#f6c21c'), (1, '#dc9612')], '#b8780c', '#5e1d10'),
    'grey':   ([(0, '#f2f2f2'), (.45, '#d2d2d2'), (.85, '#b0b0b0'), (1, '#9a9a9a')], '#8c8c8c', '#5e5e5e'),
}

def face_ball(defs, cx, cy, r, pal='yellow'):
    stops, edge, ink = FACE[pal]
    face = rad(stops, cx=.42, cy=.32, r=.75)
    defs.append(face[1])
    g = f'<circle cx="{cx}" cy="{cy}" r="{r}" fill="url(#{face[0]})" stroke="{edge}" stroke-width="{r * .1:.2f}"/>'
    g += f'<ellipse cx="{cx - r * .08:.2f}" cy="{cy - r * .5:.2f}" rx="{r * .58:.2f}" ry="{r * .32:.2f}" fill="#ffffff" fill-opacity=".5"/>'
    return g, ink

def oval_eye(cx, cy, s, ink, look=(0, .7)):
    """The Messenger eye: a tall white oval with a dark rim and the pupil low in it."""
    rx, ry = 1.45 * s, 2.05 * s
    cid = uid('e')
    g = f'<clipPath id="{cid}"><ellipse cx="{cx}" cy="{cy}" rx="{rx}" ry="{ry}"/></clipPath>'
    g += f'<ellipse cx="{cx}" cy="{cy}" rx="{rx}" ry="{ry}" fill="#ffffff"/>'
    g += (f'<ellipse cx="{cx + look[0] * s}" cy="{cy + look[1] * s}" rx="{1.25 * s}" ry="{1.45 * s}" fill="{ink}" '
          f'clip-path="url(#{cid})"/>')
    g += f'<ellipse cx="{cx}" cy="{cy}" rx="{rx}" ry="{ry}" fill="none" stroke="{ink}" stroke-width="{.55 * s:.2f}"/>'
    g += f'<circle cx="{cx + .35 * s}" cy="{cy + .2 * s}" r="{.38 * s}" fill="#ffffff" fill-opacity=".9"/>'
    return g

def squint(cx, cy, s, ink, flip=1):
    """A closed, squeezed eye: a bent line."""
    return (f'<path d="M{cx - 1.6 * s * flip} {cy - 1 * s} Q{cx + .2 * s * flip} {cy + .4 * s} {cx + 1.6 * s * flip} {cy - .2 * s}" '
            f'fill="none" stroke="{ink}" stroke-width="{.75 * s:.2f}" stroke-linecap="round"/>')

def smiley(defs, cx, cy, r=7.5, grey=False, wink=False):
    """The Messenger emoticon face: oval eyes with low pupils and a wide grin. Grey when unavailable."""
    s = r / 7.5
    g, ink = face_ball(defs, cx, cy, r, 'grey' if grey else 'yellow')
    if wink:
        g += squint(cx - 2.6 * s, cy - 1.4 * s, s, ink)
        g += oval_eye(cx + 2.6 * s, cy - 1.6 * s, s, ink, look=(-.2, .5))
        g += (f'<path d="M{cx + 1.2 * s} {cy - 4.6 * s} Q{cx + 2.8 * s} {cy - 5.6 * s} {cx + 4.3 * s} {cy - 4.3 * s}" fill="none" '
              f'stroke="{ink}" stroke-width="{.6 * s:.2f}" stroke-linecap="round"/>')
        g += (f'<path d="M{cx - 4 * s} {cy + 2.4 * s} Q{cx + .5 * s} {cy + 6 * s} {cx + 4.4 * s} {cy + 1.2 * s}" fill="none" '
              f'stroke="{ink}" stroke-width="{1 * s:.2f}" stroke-linecap="round"/>')
        return g
    g += oval_eye(cx - 2.6 * s, cy - 1.6 * s, s, ink) + oval_eye(cx + 2.6 * s, cy - 1.6 * s, s, ink)
    g += (f'<path d="M{cx - 4.6 * s} {cy + 1.4 * s} Q{cx} {cy + 7 * s} {cx + 4.6 * s} {cy + 1.4 * s}" fill="none" '
          f'stroke="{ink}" stroke-width="{1.15 * s:.2f}" stroke-linecap="round"/>')
    return g

def nudge_icon(defs, cx, cy):
    """A dizzy grey face (one eye wide, one squeezed, wobbly mouth) shaking between sound lines."""
    s = 6 / 7.5
    g, ink = face_ball(defs, cx, cy, 6, 'grey')
    g += oval_eye(cx - 2.2 * s, cy - 1.4 * s, s, ink, look=(.3, .2))
    g += squint(cx + 2.6 * s, cy - 1.4 * s, s, ink, flip=-1)
    g += (f'<path d="M{cx - 3.4 * s} {cy + 3.4 * s} q{1 * s} {-1.4 * s} {2 * s} 0 t{2 * s} 0 t{2 * s} 0" fill="none" '
          f'stroke="{ink}" stroke-width="{.8 * s:.2f}" stroke-linecap="round"/>')
    for k, a in ((8.2, .9), (10.6, .6)):
        g += (f'<path d="M{cx - k} {cy - 4.4} Q{cx - k - 2} {cy} {cx - k} {cy + 4.4} M{cx + k} {cy - 4.4} Q{cx + k + 2} {cy} {cx + k} {cy + 4.4}" '
              f'fill="none" stroke="#707070" stroke-width=".8" stroke-opacity="{a}" stroke-linecap="round"/>')
    return g

def voice_icon(defs, x, y):
    """A white speech bubble with a small speaker in it."""
    g = (f'<path d="M{x + 8} {y + .5} C{x + 12.4} {y + .5} {x + 15.5} {y + 3} {x + 15.5} {y + 6.2} C{x + 15.5} {y + 9.4} {x + 12.8} {y + 11.6} {x + 9.6} {y + 11.9} '
         f'L{x + 8.6} {y + 15.4} L{x + 7.2} {y + 11.9} C{x + 3.4} {y + 11.6} {x + .5} {y + 9.4} {x + .5} {y + 6.2} C{x + .5} {y + 3} {x + 3.6} {y + .5} {x + 8} {y + .5} Z" '
         f'fill="#ffffff" stroke="#8a96a0" stroke-width=".7" stroke-linejoin="round"/>')
    g += (f'<path d="M{x + 10.2} {y + 2.8} L{x + 6} {y + 6.4} L{x + 10.2} {y + 9.6} Z M{x + 8.4} {y + 4.4} L{x + 8.4} {y + 8.2}" '
          f'fill="none" stroke="#24408a" stroke-width=".75" stroke-linejoin="round"/>')
    return g

def font_icon(defs, x, y):
    """'A|B' in a serif face, with a black text cursor (curled ends) between the letters."""
    g = text('A', x - .4, y + 12, 10.5, '#2b47b4', font=SERIF_B)
    g += text('B', x + 9.4, y + 12, 10.5, '#2b47b4', font=SERIF_B)
    m = x + 7.6
    g += (f'<path d="M{m - 2.2} {y + .8} Q{m} {y + .6} {m} {y + 2.6} L{m} {y + 13} Q{m} {y + 15} {m - 2.2} {y + 14.8} '
          f'M{m + 2.2} {y + .8} Q{m} {y + .6} {m} {y + 2.6} M{m} {y + 13} Q{m} {y + 15} {m + 2.2} {y + 14.8}" '
          f'fill="none" stroke="#1b1f24" stroke-width=".85" stroke-linecap="round"/>')
    return g

def background_icon(defs, x, y):
    """Two overlapping photos: a green field behind, a blue landscape in front."""
    back = lin([(0, '#e4f45a'), (.5, '#a8d830'), (1, '#6aa418')])
    sky = lin([(0, '#f2fbff'), (1, '#9fd6f4')])
    hill = lin([(0, '#62b6ea'), (1, '#1a64ac')])
    defs += [back[1], sky[1], hill[1]]
    ink = '#2b4660'
    g = f'<rect x="{x + 5}" y="{y + .5}" width="10.5" height="9.5" fill="url(#{back[0]})" stroke="{ink}" stroke-width=".7"/>'
    g += f'<rect x="{x + .5}" y="{y + 4.5}" width="11" height="10" fill="url(#{sky[0]})" stroke="{ink}" stroke-width=".7"/>'
    g += (f'<path d="M{x + .85} {y + 9} Q{x + 4} {y + 7} {x + 7} {y + 8.6} T{x + 11.15} {y + 8.2} L{x + 11.15} {y + 14.15} L{x + .85} {y + 14.15} Z" '
          f'fill="url(#{hill[0]})"/>')
    g += (f'<path d="M{x + .85} {y + 11.2} Q{x + 4} {y + 9.6} {x + 7} {y + 11} T{x + 11.15} {y + 10.6}" fill="none" '
          f'stroke="#ffffff" stroke-width=".7" stroke-opacity=".85"/>')
    return g

def pen_icon(defs, x, y):
    """A pale blue quill feather over a dark writing line (handwriting)."""
    f = lin([(0, '#f4faff'), (.45, '#bcd9f3'), (1, '#6fa5dc')], 0, 0, 1, 1)
    defs.append(f[1])
    g = (f'<path d="M{x + 2.4} {y + 12.4} C{x + 4.6} {y + 7.6} {x + 8.4} {y + 2.6} {x + 13.8} {y + .8} '
         f'C{x + 13.6} {y + 4.6} {x + 10.4} {y + 9.2} {x + 4.2} {y + 11.6} Z" fill="url(#{f[0]})" stroke="#3f6b95" stroke-width=".55" stroke-linejoin="round"/>')
    g += f'<path d="M{x + 2.4} {y + 12.4} Q{x + 7} {y + 6.4} {x + 11.4} {y + 3.6}" fill="none" stroke="#3f6b95" stroke-width=".45"/>'
    g += f'<rect x="{x + .5}" y="{y + 13.2}" width="13.5" height="1.1" fill="#34383d"/>'
    return g

def colour_icon(defs, x, y):
    """A serif 'A' in a glossy blue."""
    a = lin([(0, '#a9ccff'), (.45, '#4f86f2'), (1, '#1240c8')])
    defs.append(a[1])
    g = text('A', x - 1.2, y + 13.4, 17, f'url(#{a[0]})', font=SERIF_B)
    return g

TOOLBAR_BG = [(0, '#ffffff'), (.036, '#fcfeff'), (.07, '#f3fcff'), (.25, '#edfaff'), (.33, '#e9f9ff'), (.5, '#e2f4fb'),
              (.501, '#d8eaf1'), (.89, '#d8eaf1'), (.9, '#dbedf4'), (.93, '#e9f9ff'), (.96, '#e9f9ff'), (.965, '#bdd5df'), (1, '#bdd5df')]

@art('im-toolbar', 275, 28)
def toolbar(w, h):
    d = []
    bg = lin(TOOLBAR_BG, 0, 0, 0, 28, units='userSpaceOnUse')
    hot = lin([(0, '#f2fbfe'), (.5, '#e7f6fc'), (1, '#e7f6fc')])
    d += [bg[1], hot[1]]
    b = f'<rect width="{w}" height="27" fill="url(#{bg[0]})"/>'
    b += f'<rect x="251" y="1" width="22" height="26" fill="url(#{hot[0]})"/>'
    b += '<rect width="275" height="1" fill="#ffffff"/><rect y="27" width="275" height="1" fill="#bdd5df"/>'
    b += '<rect x="1" y="1" width="1" height="26" fill="#bdd5df"/><rect x="2" y="1" width="1" height="26" fill="#e5f7fe"/>'
    b += '<rect x="273" y="1" width="1" height="26" fill="#bdd5df"/><rect x="274" y="1" width="1" height="27" fill="#ffffff"/>'
    for sx in (145, 227, 250):
        b += f'<rect x="{sx}" y="2" width="1" height="24" fill="#bdd5df"/><rect x="{sx + 1}" y="2" width="1" height="24" fill="#ffffff" fill-opacity=".8"/>'
    b += smiley(d, 13.5, 13.5) + menu_arrow(27, 13)
    # the buttons that are unavailable here are drawn faded, as in the original
    b += f'<g opacity=".55">{smiley(d, 51.5, 13.5, grey=True, wink=True)}</g>' + menu_arrow(65, 13)
    b += f'<g opacity=".5">{nudge_icon(d, 94, 13.5)}{voice_icon(d, 117, 6)}</g>'
    b += font_icon(d, 158, 6) + background_icon(d, 184, 6) + menu_arrow(205, 13)
    b += f'<g opacity=".6">{pen_icon(d, 231, 6)}</g>' + colour_icon(d, 255, 7)
    return svg(w, h, d, b)

# ---- the sky band above the conversation ----
def sky_base(defs, w, h_sky, stops=None):
    stops = stops or [(0, '#66c3ef'), (.013, '#66c3ef'), (.014, '#36a3d7'), (.05, '#3bb2ea'), (.1, '#3bb2ea'),
                      (.3, '#5dbeec'), (.52, '#94d3f0'), (.75, '#c8e6f4'), (1, '#e2f0f6')]
    g = lin(stops, 0, 0, 0, h_sky, units='userSpaceOnUse')
    defs.append(g[1])
    return f'<rect width="{w}" height="{h_sky}" fill="url(#{g[0]})"/>'

def soft(defs, d, a, fade='down'):
    """A light panel of the skyline: white, fading out downwards (or upwards)."""
    g = lin([(0, '#ffffff', a), (1, '#ffffff', a * .15)] if fade == 'down' else [(0, '#ffffff', a * .15), (1, '#ffffff', a)])
    defs.append(g[1])
    if not any('id="soften"' in x for x in defs):
        # the skyline panels are out of focus in the original: blur their edges
        defs.append('<filter id="soften" x="-20%" y="-20%" width="140%" height="140%"><feGaussianBlur stdDeviation="2.6"/></filter>')
    return f'<path d="{d}" fill="url(#{g[0]})" filter="url(#soften)"/>'

@art('im-band-right', 287, 135)
def band_right(w, h):
    d = []
    b = sky_base(d, w, 80)
    glow = rad([(0, '#ffffff', .55), (1, '#ffffff', 0)], cx=135, cy=28, r=95, units='userSpaceOnUse',
               transform='translate(135 28) scale(1 .55) translate(-135 -28)')
    d.append(glow[1])
    b += f'<rect y="2" width="{w}" height="78" fill="url(#{glow[0]})"/>'
    b += soft(d, 'M35 9 L70 9 L70 45 L35 45 Z', .1)
    b += soft(d, 'M70 2 L160 2 L160 45 L70 45 Z', .18)
    b += soft(d, 'M165 16 L205 4 L205 45 L165 45 Z', .14)
    b += soft(d, 'M0 45 L35 45 L80 64 L140 64 L162 45 L287 45 L287 80 L0 80 Z', .2)
    # the bright floor line and its shadow, under the name
    line = lin([(0, '#bed5e2', 0), (.08, '#bed5e2'), (.92, '#bed5e2'), (1, '#bed5e2', 0)], 0, 0, 1, 0)
    under = lin([(0, '#e2f0f6'), (.4, '#f2f8fb'), (1, '#ffffff')], 0, 81, 0, 135, units='userSpaceOnUse')
    d += [line[1], under[1]]
    b += f'<rect y="80" width="{w}" height="55" fill="url(#{under[0]})"/>'
    b += f'<rect y="79" width="{w}" height="1" fill="#ffffff" fill-opacity=".8"/>'
    b += f'<rect y="80" width="{w}" height="1" fill="url(#{line[0]})"/>'
    b += f'<rect y="81" width="{w}" height="2" fill="url(#{line[0]})" fill-opacity=".25"/>'
    return svg(w, h, d, b)

@art('im-band-compact', 469, 79)
def band_compact(w, h):
    d = []
    b = sky_base(d, w, 79, [(0, '#66c3ef'), (.025, '#66c3ef'), (.026, '#36a3d7'), (.06, '#3bb2ea'), (.15, '#3bb2ea'),
                            (.35, '#5dbeec'), (.6, '#8ed0ef'), (.8, '#bfe3f4'), (1, '#e2f0f6')])
    glow = rad([(0, '#ffffff', .6), (1, '#ffffff', 0)], cx=300, cy=30, r=170, units='userSpaceOnUse',
               transform='translate(300 30) scale(1 .35) translate(-300 -30)')
    d.append(glow[1])
    b += f'<rect y="3" width="{w}" height="76" fill="url(#{glow[0]})"/>'
    b += soft(d, 'M95 5 L300 5 L300 41 L0 41 L0 15 L95 15 Z', .14)
    b += soft(d, 'M145 41 L300 41 L330 3 L345 3 L300 79 L220 79 Z', .22)
    b += soft(d, 'M300 79 Q360 30 469 12 L469 79 Z', .22)
    b += soft(d, 'M360 79 Q400 50 469 40 L469 79 Z', .2)
    return svg(w, h, d, b)

# ---- picture frames around the conversation pictures (the picture itself shows through) ----
from avatar import frame, picture  # noqa: E402

def frame_around(defs, px, py, pw, ph, band, kind='online', **kw):
    g, _ = frame(defs, px - band - 2, py - band - 2, pw + 2 * band + 4, ph + 2 * band + 4, band, kind, **kw)
    return g

art('im-peer-frame', 146, 134)(lambda w, h: (lambda d: svg(w, h, d, frame_around(d, 27, 20, 94, 94, 8, r=9, glow_px=4, bulge=1.4, unit=1)))([]))
art('im-my-tile', 146, 132)(lambda w, h: (lambda d: svg(w, h, d, frame_around(d, 25, 17, 94, 94, 8, r=9, glow_px=4, bulge=1.4, unit=1)))([]))
art('im-peer-frame-small', 56, 58)(lambda w, h: (lambda d: svg(w, h, d, frame(d, 1, 0, 58, 58, 4, 'online', r=6.5, bulge=.6)[0]))([]))
art('im-my-tile-small', 80, 70)(lambda w, h: (lambda d: svg(w, h, d, frame(d, 13, 8, 58, 58, 4, 'online', r=6.5, bulge=.6)[0]))([]))

@art('im-avatar-small', 32, 32)
def avatar_small(w, h):
    d = []
    fg, (px, py, pw, ph) = frame(d, 0, 0, 32, 31, 3, 'online', r=3, glow_px=3, bulge=.3, shadow=False)
    return svg(w, h, d, fg + picture(d, px, py, pw, ph, 'grey'))

def round_button(defs, x, y, w, h, face, edge, arrow):
    f = lin(face)
    defs.append(f[1])
    g = rr(x + .5, y + .5, w - 1, h - 1, 3, fill=f'url(#{f[0]})', stroke=edge)
    g += rr(x + 1.5, y + 1.5, w - 3, h - 3, 2, fill='none', stroke='#ffffff', extra=' stroke-opacity=".55"')
    cx, cy = x + w / 2, y + h / 2
    g += f'<path d="M{cx - 3} {cy - 1.6} h6 v1 l-2.2 2.3 h-1.6 l-2.2 -2.3 Z" fill="{arrow}"/>'
    return g

@art('im-peer-chevron', 24, 26)
def peer_chevron(w, h):
    d = []
    return svg(w, h, d, round_button(d, 3, 3, 13, 13, [(0, '#c2e8fb'), (.45, '#8fd0f0'), (.55, '#6ab4d8'), (1, '#9fd6f0')], '#3e85a5', '#203b47'))

@art('im-my-chevron', 24, 24)
def my_chevron(w, h):
    d = []
    return svg(w, h, d, round_button(d, 2, 1, 13, 12, [(0, '#fafdfe'), (.45, '#e6e9ea'), (.55, '#c9cccd'), (1, '#e9ecee')], '#8d9193', '#4c4e4e'))

# ---- contact list glyphs ----
@art('glyph-group2', 16, 16)
def glyph_group(w, h):
    """Three stacked chat windows, traced pixel for pixel from the original glyph:
    the bottom one at the back, then the left one, the top-right one in front.
    Each has a soft grey shadow to its lower left and a pale blue text bar."""
    d = []
    bar = lin([(0, '#b3d6f4'), (.5, '#b3d6f4'), (.5001, '#cee6fa'), (1, '#cee6fa')])
    d.append(bar[1])
    def win(x0, y0, x1, y1, bx0, by, bw, bh, barfill):
        # x0..x1, y0..y1 are the pixel columns/rows of the outline
        g = rr(x0 - .5, y0 + 1, x1 - x0 + 1, y1 - y0 + .5, 1.4, fill='#000000', extra=' fill-opacity=".09"')
        g += rr(x0 + .5, y0 + .5, x1 - x0, y1 - y0, 1.1, fill='#ffffff', stroke='#758ea4', sw=.85)
        g += f'<rect x="{bx0}" y="{by}" width="{bw}" height="{bh}" fill="{barfill}"/>'
        return g
    b = '<rect width="16" height="16" fill="#ffffff"/>'
    b += win(5, 9, 12, 14, 7, 12, 4, 1, '#b9cfe1')
    b += win(2, 4, 9, 11, 4, 8, 4, 2, f'url(#{bar[0]})')
    b += win(6, 2, 13, 9, 8, 6, 4, 2, f'url(#{bar[0]})')
    return svg(w, h, d, b)

@art('glyph-favorite', 18, 18)
def glyph_favorite(w, h):
    d = []
    bg = lin([(0, '#f2f8fb'), (1, '#f9fcfd')])
    star = lin([(0, '#fff0a0'), (.4, '#f8d040'), (1, '#f0a020')])
    d += [bg[1], star[1]]
    import math
    pts = []
    for i in range(10):
        r = 8 if i % 2 == 0 else 3.6
        a = -math.pi / 2 + i * math.pi / 5
        pts.append(f'{9 + r * math.cos(a):.2f} {9.6 + r * math.sin(a):.2f}')
    b = f'<rect width="18" height="18" fill="url(#{bg[0]})"/>'
    b += f'<path d="M{" L".join(pts)} Z" fill="url(#{star[0]})" stroke="#de772f" stroke-width=".9" stroke-linejoin="round"/>'
    b += '<ellipse cx="8" cy="7.6" rx="2.2" ry="1.4" fill="#ffffff" fill-opacity=".55"/>'
    return svg(w, h, d, b)

@art('info-icon', 14, 14)
def info_icon(w, h):
    d = []
    glass = rad([(0, '#ffffff'), (.6, '#e1f3fd'), (1, '#a9c3dc')], cx=.4, cy=.35, r=.7)
    d.append(glass[1])
    b = '<rect width="14" height="14" fill="#ffffc5"/>'
    b += f'<circle cx="7" cy="6.6" r="6.2" fill="url(#{glass[0]})" stroke="#8a9cb8" stroke-width=".7"/>'
    b += '<circle cx="7" cy="3.4" r="1.2" fill="#295183"/><path d="M5.6 5.6 h2.3 v4.6 h1 v1.2 h-3.6 v-1.2 h1 v-3.4 h-.7 Z" fill="#295183"/>'
    return svg(w, h, d, b)

@art('tray', 16, 16)
def tray(w, h):
    import os, re
    from svglib import OUT
    src = open(os.path.join(OUT, 'app.svg')).read()
    inner = re.sub(r'^.*?<svg[^>]*>', '', src, flags=re.S)
    inner = inner[:inner.rindex('</svg>')]
    inner = re.sub(r'<metadata>.*?</metadata>', '', inner, flags=re.S)
    m = re.search(r'viewBox="0 0 ([\d.]+) ([\d.]+)"', src)
    s = 16 / float(m.group(1))
    return svg(w, h, [], f'<g transform="scale({s})">{inner}</g>')

# ---- status menu plate and the yellow info bar ----
from signin import gem  # noqa: E402

@art('status-menu', 282, 108)
def status_menu(w, h):
    d = []
    b = '<rect width="282" height="108" fill="#f0f0f0"/>'
    b += '<path d="M.5 108 V.5 H281.5 V108" fill="none" stroke="#a0a0a0"/>'
    for y in (78, 105):
        b += f'<rect x="4" y="{y}" width="274" height="1" fill="#a0a0a0"/><rect x="4" y="{y + 1}" width="274" height="1" fill="#ffffff"/>'
    for i, st in enumerate(('online', 'busy', 'away', 'offline')):
        b += gem(9, 7 + i * 18, st, d)
    return svg(w, h, d, b)

@art('info-bar', 280, 36)
def info_bar(w, h):
    d = []
    bg = lin([(0, '#ffffeb'), (.25, '#ffffcc'), (1, '#ffffc5')])
    glass = rad([(0, '#ffffff'), (.6, '#e1f3fd'), (1, '#a9c3dc')], cx=.4, cy=.35, r=.7)
    d += [bg[1], glass[1]]
    b = f'<rect width="280" height="36" fill="url(#{bg[0]})"/>'
    b += (f'<path d="M9 2 C13.6 2 16.6 5.4 16.6 10.6 C16.6 15 14 18.6 10.6 19.6 L9.4 23.6 L8.2 19.6 C4.6 18.8 1.6 15.2 1.6 10.6 '
          f'C1.6 5.4 4.6 2 9 2 Z" fill="url(#{glass[0]})" stroke="#8a9cb8" stroke-width=".8"/>')
    b += '<circle cx="9.2" cy="5.8" r="1.4" fill="#295183"/><path d="M7.4 8.4 h2.9 v6.4 h1.2 v1.4 h-4.4 v-1.4 h1.2 v-5 h-.9 Z" fill="#295183"/>'
    return svg(w, h, d, b)
