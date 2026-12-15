"""The WLM buddy picture: the grey glossy person, its picture backgrounds, and the glass frames."""
from svglib import art, lin, rad, svg, rr, uid

# The person, traced from the sign-in picture (94x94 grid, measured off a 4x upscale).
HEAD = (47.3, 22.4, 15.2)
BODY = ('M47.3 36.8 C40 36.8 33.2 38.2 29 41.8 C24.6 45.6 22.6 52.4 21.9 59.5 C21.5 63.6 21.5 67.6 21.7 70.8 '
        'Q22.1 74.8 25.6 75 L27.7 75 L27.9 80 Q28.4 85.4 34.5 85.4 L60.1 85.4 Q66.2 85.4 66.6 80 L66.8 75 '
        'L69 75 Q72.6 74.8 72.9 70.8 C73.1 67.6 73.1 63.6 72.7 59.5 C72 52.4 70 45.6 65.6 41.8 '
        'C61.4 38.2 54.6 36.8 47.3 36.8 Z')
CREASE_L = 'M29.6 60 C29 65 28.2 70 27.8 74.8'
CREASE_R = 'M65 60 C65.6 65 66.4 70 66.8 74.8'
EDGE = '#43484c'

def buddy(defs, x=0, y=0, s=1.0):
    """The person, with the 94x94 picture's top-left at (x, y), scaled by s."""
    body_h = lin([(0, '#aeb8bf'), (.1, '#d9e0e4'), (.3, '#f6f8f9'), (.48, '#e4e9ec'), (.7, '#bcc5cc'), (.88, '#97a3ac'), (1, '#a9b3ba')],
                 20.8, 0, 73.2, 0, units='userSpaceOnUse')
    body_v = lin([(0, '#ffffff', .5), (.3, '#ffffff', 0), (.75, '#53606a', 0), (1, '#53606a', .28)],
                 0, 37, 0, 84.6, units='userSpaceOnUse')
    head = rad([(0, '#ffffff'), (.3, '#eef1f3'), (.65, '#c4ccd2'), (.92, '#99a5ae'), (1, '#8e9aa3')],
               cx=43, cy=17, r=20, fx=40.5, fy=14.5, units='userSpaceOnUse')
    for _, d in (body_h, body_v, head):
        defs.append(d)
    if not any('id="budshadow"' in d for d in defs):
        defs.append('<filter id="budshadow" x="-20%" y="-20%" width="140%" height="140%"><feGaussianBlur stdDeviation="1.6"/></filter>')
    hx, hy, hr = HEAD
    g = f'<g transform="translate({x} {y}) scale({s})">'
    # soft shadow down and to the right
    g += (f'<g transform="translate(1.8 2.2)" fill="#2c3a44" fill-opacity=".32" filter="url(#budshadow)">'
          f'<path d="{BODY}"/><circle cx="{hx}" cy="{hy}" r="{hr}"/></g>')
    g += f'<path d="{BODY}" fill="url(#{body_h[0]})"/><path d="{BODY}" fill="url(#{body_v[0]})"/>'
    # the arms: a soft shade inside each crease, a light edge beside it
    for w, a in ((3.6, .10), (2, .16)):
        g += f'<path d="{CREASE_L}" transform="translate(1.2 0)" fill="none" stroke="#5b6670" stroke-width="{w}" stroke-opacity="{a}" stroke-linecap="round"/>'
        g += f'<path d="{CREASE_R}" transform="translate(-1.2 0)" fill="none" stroke="#5b6670" stroke-width="{w}" stroke-opacity="{a}" stroke-linecap="round"/>'
    g += f'<path d="{BODY}" fill="none" stroke="#6a747b" stroke-width=".45" stroke-opacity=".35" stroke-linejoin="round"/>'
    # where the head meets the shoulders
    g += f'<ellipse cx="{hx}" cy="38" rx="9" ry="1.8" fill="#5b6670" fill-opacity=".22"/>'
    g += f'<circle cx="{hx}" cy="{hy}" r="{hr}" fill="url(#{head[0]})" stroke="#6a747b" stroke-width=".45" stroke-opacity=".35"/>'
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

def frame(defs, x, y, w, h, band, kind='plain', r=None, shadow=True, glow_px=None, bulge=1.0):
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

@art('im-avatar-default', 94, 94)
def avatar_default(w, h):
    d = []
    return svg(w, h, d, picture(d, 0, 0, 94, 94, 'sky', rays=.45))
art('im-avatar-default-mine', 94, 94)(avatar_default)
