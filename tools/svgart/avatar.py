"""The WLM buddy picture: the grey glossy person, its picture backgrounds, and the glass frames."""
from svglib import art, lin, rad, svg, rr, uid

# The person, measured row by row off the 94 px default picture (im-avatar-default.png): the edge of
# the grey figure against the sky, less the soft shadow and anti-aliased rim round it.
HEAD = (47.6, 22.6, 15.5)
BODY = 'M47.6 35.6 C38.5 35.8 34 38.2 31.3 40.9 C28.9 43.2 26.8 45.5 25.4 47.8 C24.1 50.2 23.2 53.0 22.6 55.8 C21.9 59.1 21.6 62.4 21.5 65.7 C21.5 68.5 21.7 70.8 22.4 72.7 C23.0 74.2 24.6 75.4 26.3 75.7 C27.5 75.9 28.1 76.4 28.4 77.4 C28.8 79.1 29.5 80.8 30.8 82.3 C32.5 84.3 35.1 85.3 38.4 85.6 L57.1 85.6 C60.4 85.3 63.1 84.3 64.8 82.5 C66.1 81.2 66.9 79.5 67.4 77.8 C67.7 76.9 68.3 76.1 69.5 75.7 C71.4 75.3 73.0 74.2 73.6 72.7 C74.1 70.8 74.1 68.5 74.0 65.7 C73.9 62.4 73.4 59.1 72.6 56.3 C71.9 53.0 70.5 50.2 68.6 47.7 C67.1 45.5 65.7 43.2 63.7 41.3 C61 38.2 56.7 35.8 47.6 35.6 Z'
# the inner edge of each arm, from the armpit down to where the sleeve ends
CREASE_L = 'M32.5 50.6 C31.2 53.9 30.4 56.7 30.0 59.6 C29.5 63.3 28.8 67.1 28.5 70.4 C28.3 72.7 28.1 74.6 28.3 76.1'
CREASE_R = 'M61.9 48.3 C63.1 52.5 63.7 55.8 63.8 59.1 C64.2 63.3 64.8 67.1 65.7 70.4 C66.5 73.2 67.7 75.0 69.4 75.8'
EDGE = '#43484c'

def buddy(defs, x=0, y=0, s=1.0):
    """The person, with the 94x94 picture's top-left at (x, y), scaled by s. Colours sampled off
    im-avatar-default.png: lit from the upper left, the torso falls off to slate grey on the right,
    each arm is parted from the torso by a dark crease with a light ridge on the arm side."""
    X = lambda px: (px - 20.3) / 55
    body_h = lin([(0, '#a3aeb6'), (X(23), '#e2e8ec'), (X(27), '#c6ced3'), (X(31), '#d6dde2'), (X(36), '#f1f5f7'),
                  (X(40), '#eef3f5'), (X(45), '#d3dadf'), (X(51), '#b2bcc3'), (X(57), '#99a5ae'), (X(62), '#818e98'),
                  (X(66), '#7c8892'), (X(68.5), '#b9c3c9'), (X(71), '#a3aeb5'), (1, '#86939c')],
                 20.3, 0, 75.3, 0, units='userSpaceOnUse')
    body_v = lin([(0, '#ffffff', .25), (.18, '#ffffff', 0), (.62, '#3e4a54', 0), (1, '#3e4a54', .3)],
                 0, 37, 0, 88.7, units='userSpaceOnUse')
    head = rad([(0, '#f3f6f8'), (.22, '#e0e6ea'), (.55, '#b9c4cb'), (.82, '#97a4ad'), (1, '#7b8791')],
               cx=45.5, cy=20.5, r=18.5, fx=40.5, fy=16.5, units='userSpaceOnUse')
    for _, d in (body_h, body_v, head):
        defs.append(d)
    if not any('id="budshadow"' in d for d in defs):
        defs.append('<filter id="budshadow" x="-20%" y="-20%" width="140%" height="140%"><feGaussianBlur stdDeviation="1.3"/></filter>')
    if not any('id="budsoft"' in d for d in defs):
        defs.append('<filter id="budsoft" x="-20%" y="-20%" width="140%" height="140%"><feGaussianBlur stdDeviation=".75"/></filter>')
    hx, hy, hr = HEAD
    g = f'<g transform="translate({x} {y}) scale({s})">'
    # soft shadow down and to the right
    g += (f'<g transform="translate(1.6 1.4)" fill="#2c3a44" fill-opacity=".3" filter="url(#budshadow)">'
          f'<path d="{BODY}"/><circle cx="{hx}" cy="{hy}" r="{hr}"/></g>')
    g += f'<path d="{BODY}" fill="url(#{body_h[0]})"/><path d="{BODY}" fill="url(#{body_v[0]})"/>'
    # the arms: a dark crease, a light ridge on the arm side of it
    cid = uid('c')
    defs.append(f'<clipPath id="{cid}"><path d="{BODY}"/></clipPath>')
    g += f'<g clip-path="url(#{cid})" filter="url(#budsoft)" fill="none" stroke-linecap="round">'
    g += f'<path d="{CREASE_L}" stroke="#5f6b75" stroke-width="1.7" stroke-opacity=".6"/>'
    g += f'<path d="{CREASE_R}" stroke="#56626c" stroke-width="2" stroke-opacity=".55"/>'
    g += f'<path d="{CREASE_L}" transform="translate(-2.2 0)" stroke="#ffffff" stroke-width="1.8" stroke-opacity=".2"/>'
    g += f'<path d="{CREASE_R}" transform="translate(2.4 0)" stroke="#ffffff" stroke-width="1.8" stroke-opacity=".3"/>'
    # where the head shades the shoulders
    g += f'<ellipse cx="{hx + 2.5}" cy="37.6" rx="10" ry="2.6" fill="#4f5b65" stroke="none" fill-opacity=".5"/>'
    g += '</g>'
    g += f'<path d="{BODY}" fill="none" stroke="#5d6871" stroke-width=".7" stroke-opacity=".75" stroke-linejoin="round"/>'
    g += f'<circle cx="{hx}" cy="{hy}" r="{hr}" fill="url(#{head[0]})" stroke="#5d6871" stroke-width=".7" stroke-opacity=".75"/>'
    g += '</g>'
    return g

# Picture backgrounds, top half then the glossy "horizon" and the lower half.
BACKS = {
    'grey':  (('#f7f7f7', '#cbd1d5'), ('#b9c2c8', '#c1d6e3')),
    'sky':   (('#8dcdeb', '#becbd1'), ('#abbbc4', '#c1d6e3')),
    'deep':  (('#69bfe8', '#96bdcf'), ('#7caac1', '#a3cadd')),
}

def picture(defs, x, y, w, h, back='grey', person=True, rays=None):
    """A w x h buddy picture at (x, y): the background, and the person scaled to fit."""
    (t0, t1), (b0, b1) = BACKS[back]
    top = lin([(0, t0), (1, t1)], 0, y, 0, y + h * .5, units='userSpaceOnUse')
    bot = lin([(0, b0), (1, b1)], 0, y + h * .48, 0, y + h, units='userSpaceOnUse')
    defs += [top[1], bot[1]]
    cid = uid('c')
    defs.append(f'<clipPath id="{cid}"><rect x="{x}" y="{y}" width="{w}" height="{h}"/></clipPath>')
    g = f'<g clip-path="url(#{cid})">'
    g += f'<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="url(#{top[0]})"/>'
    hz = h * .48
    g += (f'<path d="M{x} {y + hz - h * .02} Q{x + w / 2} {y + hz + h * .06} {x + w} {y + hz - h * .02} '
          f'L{x + w} {y + h} L{x} {y + h} Z" fill="url(#{bot[0]})"/>')
    if rays:
        # soft light in the top right corner, as in the sky pictures
        rid = rad([(0, '#ffffff', rays), (1, '#ffffff', 0)], cx=x + w * .9, cy=y, r=w * .45, units='userSpaceOnUse',
                  transform=f'translate({x + w * .9} {y}) rotate(-35) scale(1.6 .7) translate({-(x + w * .9)} {-y})')
        defs.append(rid[1])
        g += f'<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="url(#{rid[0]})"/>'
    if person:
        g += buddy(defs, x, y, w / 94)
    g += '</g>'
    return g

# Glass frames, traced from the contact list and sign-in pictures. Each kind:
# band colours top to bottom, outline, the dark line round the picture, glow (None = drop shadow).
FRAMES = {
    'plain':   ([(0, '#ffffff', .9), (.1, '#e4f4fb', .75), (.35, '#c8e6f2', .6), (.85, '#bfe0ee', .7), (.955, '#c4e6f3', .85), (.97, '#6fd6ec'), (1, '#4cc6e0')],
                '#6f93a6', '#2e3338', None),
    'online':  ([(0, '#e6fbff', .55), (.12, '#c8eef6', .3), (.3, '#9ee88a', .3), (.6, '#5cd830', .5), (.8, '#4ccf22', .8), (.9, '#5af02a'), (1, '#8cff5c')], '#2c7a10', '#2e3d2a', '#5cff2a'),
    'busy':    ([(0, '#fff6f4', .55), (.16, '#f9d4ce', .45), (.3, '#f0a69a', .45), (.55, '#ea6a5a', .6), (.78, '#d8402e', .8), (.9, '#ff6450'), (1, '#ff9a8a')], '#8a1a10', '#3d2a2a', '#ff4a36'),
    'away':    ([(0, '#fffaf0', .55), (.16, '#fdebc8', .45), (.3, '#f8cc88', .45), (.55, '#f5ae44', .6), (.78, '#ea921c', .8), (.9, '#ffb438'), (1, '#ffd486')], '#9a5a08', '#3d342a', '#ffae2a'),
    'offline': ([(0, '#ffffff'), (.16, '#eef3f6'), (.32, '#ccd7de'), (.78, '#b9c6ce'), (.9, '#d2dee5'), (1, '#e8eff3')], '#6f7b83', '#3a3f44', None),
}

def _plain_frame(defs, x, y, w, h, band, kind='plain', r=None, shadow=True, glow_px=None, bulge=1.0):
    """A glass picture frame: the pillow-shaped outer box (x, y, w, h), a glass band `band`
    wide, and the picture inside. Returns the drawing and the picture's rectangle."""
    stops, outline, inner, glow = FRAMES[kind]
    r = r if r is not None else band + 2
    ix, iy, iw, ih = x + band + 1, y + band + 1, w - 2 * band - 2, h - 2 * band - 2
    k = r * .45
    bx, by = bulge, bulge * .7
    edge = (f'M{x} {y + r} C{x} {y + k} {x + k} {y} {x + r} {y} Q{x + w / 2} {y - by} {x + w - r} {y} '
            f'C{x + w - k} {y} {x + w} {y + k} {x + w} {y + r} '
            f'Q{x + w + bx} {y + h / 2} {x + w} {y + h - r} C{x + w} {y + h - k} {x + w - k} {y + h} {x + w - r} {y + h} '
            f'Q{x + w / 2} {y + h + by} {x + r} {y + h} C{x + k} {y + h} {x} {y + h - k} {x} {y + h - r} '
            f'Q{x - bx} {y + h / 2} {x} {y + r} Z')
    hole = f'M{ix + 1} {iy + 1} L{ix + 1} {iy + ih - 1} L{ix + iw - 1} {iy + ih - 1} L{ix + iw - 1} {iy + 1} Z'
    fid = uid('f')
    g = ''
    if shadow:
        sd = max(band * .25, .8)
        if glow:
            defs.append(f'<filter id="{fid}" x="-30%" y="-30%" width="160%" height="160%"><feGaussianBlur stdDeviation="{sd * 1.3:.2f}"/></filter>')
            gl = lin([(0, glow, .08), (.5, glow, .35), (1, glow, .95)], 0, y, 0, y + h, units='userSpaceOnUse')
            defs.append(gl[1])
            g += f'<path d="{edge} {hole}" fill-rule="evenodd" transform="translate(0 {sd * .6:.2f})" fill="url(#{gl[0]})" filter="url(#{fid})"/>'
        else:
            defs.append(f'<filter id="{fid}" x="-30%" y="-30%" width="160%" height="160%"><feGaussianBlur stdDeviation="{sd:.2f}"/></filter>')
            g += f'<path d="{edge} {hole}" fill-rule="evenodd" transform="translate({sd * .3:.2f} {sd * 1.4:.2f})" fill="#1c2a33" fill-opacity=".34" filter="url(#{fid})"/>'
    bandg = lin(stops, 0, y, 0, y + h, units='userSpaceOnUse')
    defs.append(bandg[1])
    g += f'<path d="{edge} {hole}" fill="url(#{bandg[0]})" fill-rule="evenodd"/>'
    # roundness of the glass: darker toward the outside edge on the sides, lighter toward the picture
    side = lin([(0, '#000000', .14), (band / w, '#ffffff', .22), (band / w + .001, '#ffffff', 0),
                (1 - band / w - .001, '#ffffff', 0), (1 - band / w, '#ffffff', .18), (1, '#000000', .14)], x, 0, x + w, 0, units='userSpaceOnUse')
    defs.append(side[1])
    g += f'<path d="{edge} {hole}" fill="url(#{side[0]})" fill-rule="evenodd"/>'
    # the shine across the top of the glass
    shine = lin([(0, '#ffffff', .95), (1, '#ffffff', .15)], 0, y, 0, y + band + 1, units='userSpaceOnUse')
    defs.append(shine[1])
    g += (f'<path d="M{x + r * .6} {y + band * .45} Q{x + w / 2} {y + band * .1} {x + w - r * .6} {y + band * .45}" fill="none" '
          f'stroke="url(#{shine[0]})" stroke-width="{max(band * .35, .7):.2f}" stroke-linecap="round"/>')
    ol = lin([(0, '#ffffff', .9), (.3, outline, .55), (1, outline, 1)], 0, y, 0, y + h, units='userSpaceOnUse')
    defs.append(ol[1])
    g += f'<path d="{edge}" fill="none" stroke="url(#{ol[0]})" stroke-width="{.9 if band > 5 else .7}"/>'
    # the picture's own edge: a white line on the glass, then a thin dark line
    lw = .55 if band > 5 else .45
    g += f'<rect x="{ix + .75}" y="{iy + .75}" width="{iw - 1.5}" height="{ih - 1.5}" fill="none" stroke="#ffffff" stroke-width=".5" stroke-opacity=".55"/>'
    g += f'<rect x="{ix + 1 + lw / 2}" y="{iy + 1 + lw / 2}" width="{iw - 2 - lw}" height="{ih - 2 - lw}" fill="none" stroke="{inner}" stroke-width="{lw}" stroke-opacity=".9"/>'
    return g, (ix + 1 + lw, iy + 1 + lw, iw - 2 - 2 * lw, ih - 2 - 2 * lw)

import colorsys as _cs

# The status frame, sampled pixel by pixel from the original contact-list picture (58 px frame,
# band 4). Positions run top (0) to bottom (1) of the frame. The top band is clear glass (the sky shows
# through); the sides turn from mint to lime going down; the bottom is bright lime with a pale rim.
STATUS_BAND = [(0, '#ffffff', 0), (.08, '#ffffff', 0), (.12, '#b0e0d1', .3), (.2, '#9ed59d', .5), (.34, '#9ed59d'),
               (.52, '#7cc95e'), (.7, '#79d055'), (.88, '#82dc5d'), (.905, '#67f92f'), (.94, '#4bf908'), (.97, '#4bff06'),
               (.985, '#89fe5c'), (1, '#c5fcb0')]
STATUS_OUTLINE = [(0, '#5189a3', 0), (.2, '#6099a5', 0), (.26, '#61986a', .75), (.35, '#61986a'), (.52, '#49962f'), (.7, '#4d9a34'), (.95, '#3f8a2a'), (1, '#4f6347')]
STATUS_INNER = [(0, '#506a74', .4), (.17, '#4c6b67', .6), (.35, '#4d7249'), (.52, '#337123'), (.7, '#277a09'), (.88, '#237e01'), (1, '#299201')]
STATUS_PALE = [(0, '#d2ecf5', .4), (.17, '#d0e9ea', .5), (.35, '#d4ecd3'), (.52, '#c4e8b7'), (.7, '#c3e9b1'), (1, '#c8f0b6')]
STATUS_GLOW = '#5fe02a'
STATUS_EDGE = [(0, '#69a484', 0), (.18, '#69a484', 0), (.23, '#69a484', .72), (.28, '#96d294'), (.33, '#a8e899'), (.39, '#aef293'),
               (.44, '#a6f986'), (.49, '#93f86c'), (.54, '#86f859'), (.6, '#7af949'), (.65, '#64ec30'), (.7, '#50d61c'), (.75, '#42ab19'),
               (.81, '#397b20'), (.86, '#6ec150'), (.91, '#9cf47c'), (.95, '#9cf47c', 0), (1, '#9cf47c', 0)]
# The contact-list frame (contact-header.png) is a different drawing from the chat one: pale near-white
# glass at the top of the sides, a sharp "horizon" from light to mid green half way down, a bright lime
# edge highlight, and no pale line inside the bottom rim. Sampled from columns 15-16, rows 9-65.
HEADER_BAND = [(0, '#ffffff', .25), (.085, '#ffffff', .25), (.09, '#dcf0f0', .95), (.21, '#a1ddca'), (.38, '#97d9a5'),
               (.45, '#9cdb9f'), (.475, '#6bca67'), (.55, '#6ecf5d'), (.72, '#77e44e'), (.84, '#7ff551'), (.9, '#7ae150'),
               (.91, '#72fe3d'), (.93, '#84fd56'), (.955, '#a3fc82'), (.975, '#ccfbbb'), (1, '#ccfbbb')]
HEADER_EDGE = [(0, '#d6f0ec'), (.2, '#98d7ad'), (.38, '#a9f390'), (.55, '#85fa57'), (.72, '#56e41e'), (.88, '#4fb429'), (.92, '#427a2c'), (.96, '#427a2c', 0), (1, '#427a2c', 0)]
HEADER_PALE = [(0, '#c0e4f4'), (.3, '#cfecd7'), (.6, '#bee7b8'), (.86, '#c4f2b1'), (.88, '#c4f2b1', 0), (1, '#c4f2b1', 0)]
HEADER_OUTLINE = [(0, '#3083aa', .8), (.2, '#3a9880'), (.45, '#2a900c'), (.9, '#2b8a0a'), (1, '#3d642d')]
HEADER_INNER = [(0, '#446d6b'), (.25, '#48715b'), (.55, '#357326'), (1, '#349d0b')]
HUE = {'online': None, 'busy': -0.30, 'away': -0.22, 'offline': 'grey'}

def _tint(col, kind):
    """The green original turned to the status colour: hue turned for busy/away, greyed for offline."""
    shift = HUE.get(kind)
    if shift is None or not col.startswith('#'):
        return col
    r, g, b = (int(col[i:i + 2], 16) / 255 for i in (1, 3, 5))
    h, l, s = _cs.rgb_to_hls(r, g, b)
    if not (0.15 < h < 0.42):          # leave the blues of the glass alone
        return col
    if shift == 'grey':
        s *= .12
        h = .58
    else:
        h = (h + shift) % 1
    r, g, b = _cs.hls_to_rgb(h, l, s)
    return '#%02x%02x%02x' % (round(r * 255), round(g * 255), round(b * 255))

def _stops(stops, kind):
    return [(st[0], _tint(st[1], kind)) + tuple(st[2:]) for st in stops]

def frame(defs, x, y, w, h, band, kind='plain', r=None, shadow=True, glow_px=None, bulge=1.0, style='chat', unit=None):
    """A glass picture frame round the picture: the outer box (x, y, w, h), a glass band `band` wide.
    Returns the drawing and the picture's rectangle."""
    if kind == 'plain':
        return _plain_frame(defs, x, y, w, h, band, kind, r, shadow, glow_px, bulge)
    u = unit or band / 4.0              # one pixel of the original
    r = r if r is not None else band + 1
    ix, iy, iw, ih = x + band + 1, y + band + 1, w - 2 * band - 2, h - 2 * band - 2
    k = r * .45
    bx, by = bulge, bulge * .5
    def outline(x, y, w, h, r):
        k = r * .45
        return (f'M{x} {y + r} C{x} {y + k} {x + k} {y} {x + r} {y} Q{x + w / 2} {y - by} {x + w - r} {y} '
                f'C{x + w - k} {y} {x + w} {y + k} {x + w} {y + r} '
                f'Q{x + w + bx} {y + h / 2} {x + w} {y + h - r} C{x + w} {y + h - k} {x + w - k} {y + h} {x + w - r} {y + h} '
                f'Q{x + w / 2} {y + h + by} {x + r} {y + h} C{x + k} {y + h} {x} {y + h - k} {x} {y + h - r} '
                f'Q{x - bx} {y + h / 2} {x} {y + r} Z')
    tin = 0 if style == 'header' else u   # the chat frames' top edge sits one pixel lower than the sides
    y, h = y + tin, h - tin
    edge = outline(x, y, w, h, r)
    # strokes sit on whole pixels of the original: the outline on its first pixel, the lit edge on the second
    ring = lambda n: outline(x + n, y + n, w - 2 * n, h - 2 * n, max(r - n, u))
    ow = min(u, 1.0)                    # the outline is one screen pixel of the original, whatever its scale
    hole = f'M{ix} {iy} L{ix} {iy + ih} L{ix + iw} {iy + ih} L{ix + iw} {iy} Z'
    V = lambda stops: lin(_stops(stops, kind), 0, y, 0, y + h, units='userSpaceOnUse')
    g = ''
    if shadow:
        # the glow under the bottom edge, measured off the original: full #76cc6d on the first pixel,
        # then a green-grey that fades into the sky over about six pixels and thins out at the corners
        fid = uid('f')
        defs.append(f'<filter id="{fid}" x="-20%" y="-50%" width="140%" height="200%"><feGaussianBlur stdDeviation="{2.4 * u:.2f} {.25 * u:.2f}"/></filter>')
        # (distance below the edge in original pixels, colour, opacity); the chat one is fitted against white
        prof = ([(0, '#76cc6d', 1), (1, '#76cc6d', 1), (1.5, '#74c074', .77), (2.5, '#74c074', .51), (3.5, '#74c074', .30),
                 (4.5, '#74c074', .17), (5.5, '#74c074', .09), (6.5, '#74c074', .04), (7, '#74c074', 0)] if style == 'header' else
                [(0, '#50c824', .8), (.25, '#50c824', .77), (.75, '#50c824', .65), (1.25, '#50c824', .53), (1.75, '#50c824', .41),
                 (2.25, '#50c824', .30), (2.75, '#50c824', .20), (3.25, '#50c824', .115), (3.75, '#50c824', .05), (4.5, '#50c824', 0)])
        top, depth = y + h - 3 * u, (3 + prof[-1][0]) * u
        gl = lin([(0, _tint(prof[0][1], kind), prof[0][2])] + [((3 + t) * u / depth, _tint(c, kind), a) for t, c, a in prof],
                 0, top, 0, top + depth, units='userSpaceOnUse')
        defs.append(gl[1])
        g += (f'<rect x="{x + 2.5 * u:.2f}" y="{top:.2f}" width="{w - 3 * u:.2f}" height="{depth:.2f}" '
              f'fill="url(#{gl[0]})" filter="url(#{fid})"/>')
        # and up the sides, fading out half way up
        sid = uid('f')
        defs.append(f'<filter id="{sid}" x="-20%" y="-20%" width="140%" height="140%"><feGaussianBlur stdDeviation="{.9 * u:.2f}"/></filter>')
        sg = lin([(0, _tint(prof[1][1], kind), 0), (.45, _tint(prof[1][1], kind), 0), (.8, _tint(prof[1][1], kind), .4), (1, _tint(prof[1][1], kind), .55)],
                 0, y, 0, y + h, units='userSpaceOnUse')
        defs.append(sg[1])
        g += f'<path d="{edge}" fill="none" stroke="url(#{sg[0]})" stroke-width="{3 * u:.2f}" filter="url(#{sid})"/>'
    hdr = style == 'header'
    bandg = V(HEADER_BAND if hdr else STATUS_BAND)
    defs.append(bandg[1])
    g += f'<path d="{edge} {hole}" fill="url(#{bandg[0]})" fill-rule="evenodd"/>'
    # the glass is lit from the left: a bright column inside the left edge, a darker one inside the right
    side = lin([(0, '#ffffff', .45), (1.6 * u / w, '#ffffff', .3), (2.4 * u / w, '#ffffff', 0),
                (1 - 2.4 * u / w, '#000000', 0), (1 - 1.2 * u / w, '#000000', .1), (1, '#000000', .14)], x, 0, x + w, 0, units='userSpaceOnUse')
    defs.append(side[1])
    if hdr:
        # the bottom rim is not flat: pale at the corners, pure lime a third of the way in, lighter in the middle
        bp = lin([(0, '#e0f7d0', .55), (.19, '#d8f5c8', .5), (.31, '#3cff00', .45), (.5, '#c0ffa8', .35),
                  (.69, '#3cff00', .45), (.81, '#d8f5c8', .5), (1, '#e0f7d0', .55)], x, 0, x + w, 0, units='userSpaceOnUse')
        defs.append(bp[1])
        g += f'<rect x="{x}" y="{iy + ih:.2f}" width="{w}" height="{y + h - iy - ih - .6 * u:.2f}" fill="url(#{bp[0]})"/>'
    # the bright lime column just inside the outer edge, on both sides
    eg = V(HEADER_EDGE if hdr else STATUS_EDGE)
    defs.append(eg[1])
    g += f'<path d="{ring(1.5 * u)}" fill="none" stroke="url(#{eg[0]})" stroke-width="{u:.2f}"/>'
    # the white line just under the top edge
    wl = 1.5 * u if hdr else ow + .6 * u
    g += (f'<path d="M{x + r * .7} {y + wl} Q{x + w / 2} {y + wl - by} {x + w - r * .7} {y + wl}" fill="none" '
          f'stroke="#f2f9fc" stroke-opacity=".95" stroke-width="{.9 * u:.2f}" stroke-linecap="round"/>')
    ol = V(HEADER_OUTLINE if hdr else STATUS_OUTLINE)
    defs.append(ol[1])
    g += f'<path d="{ring(ow / 2)}" fill="none" stroke="url(#{ol[0]})" stroke-width="{ow:.2f}"/>'
    # round the picture: a pale line on the glass, then the dark line on the picture's edge
    pale, inner = (V(HEADER_PALE), V(HEADER_INNER)) if hdr else (V(STATUS_PALE), V(STATUS_INNER))
    defs += [pale[1], inner[1]]
    g += f'<rect x="{ix - .5 * u:.2f}" y="{iy - .5 * u:.2f}" width="{iw + u:.2f}" height="{ih + u:.2f}" fill="none" stroke="url(#{pale[0]})" stroke-width="{u:.2f}"/>'
    g += f'<rect x="{ix + .5 * u:.2f}" y="{iy + .5 * u:.2f}" width="{iw - u:.2f}" height="{ih - u:.2f}" fill="none" stroke="url(#{inner[0]})" stroke-width="{u:.2f}"/>'
    return g, (ix + u, iy + u, iw - 2 * u, ih - 2 * u)

@art('im-avatar-default', 94, 94)
def avatar_default(w, h):
    d = []
    return svg(w, h, d, picture(d, 0, 0, 94, 94, 'sky', rays=.45))
art('im-avatar-default-mine', 94, 94)(avatar_default)
