"""The big composed plates: the sign-in screen and the contact list header."""
from svglib import art, lin, rad, svg, rr, uid
from avatar import picture, frame

def help_icon(defs, cx, cy):
    """The round blue help button with its white question mark, and the menu arrow beside it."""
    ring = rad([(0, '#ffffff'), (.75, '#d8d8d8'), (1, '#8c8c8c')], fx=.4, fy=.3)
    ball = rad([(0, '#7aa6f0'), (.45, '#2b55c4'), (1, '#0a2580')], cx=.4, cy=.35, r=.7)
    gloss = lin([(0, '#ffffff', .8), (1, '#ffffff', .05)])
    defs += [ring[1], ball[1], gloss[1]]
    g = f'<circle cx="{cx}" cy="{cy}" r="7.6" fill="url(#{ring[0]})" stroke="#7a7a7a" stroke-width=".7"/>'
    g += f'<circle cx="{cx}" cy="{cy}" r="5.9" fill="url(#{ball[0]})" stroke="#16307e" stroke-width=".5"/>'
    g += f'<ellipse cx="{cx}" cy="{cy - 3}" rx="4.4" ry="2.6" fill="url(#{gloss[0]})"/>'
    g += (f'<path d="M{cx - 2.3} {cy - 1.9} C{cx - 2.3} {cy - 4.1} {cx + 2.6} {cy - 4.3} {cx + 2.5} {cy - 1.6} '
          f'C{cx + 2.4} {cy + .1} {cx} {cy + .2} {cx} {cy + 1.8}" fill="none" stroke="#ffffff" stroke-width="1.7" stroke-linecap="round"/>')
    g += f'<circle cx="{cx}" cy="{cy + 4.1}" r="1.05" fill="#ffffff"/>'
    return g

def menu_arrow(x, y, color='#333333'):
    """The small down arrow of a drop-down button, 5 wide, top-left at (x, y)."""
    return f'<path d="M{x} {y} L{x + 5} {y} L{x + 2.5} {y + 3} Z" fill="{color}"/>'

@art('signin-plate', 294, 661)
def signin_plate(w, h):
    d = []
    sky = lin([(0, '#3193c1'), (.015, '#36a3d7'), (.036, '#3bb1e8'), (.07, '#3bb2ea'), (.14, '#49b7eb'),
               (.29, '#7ecbee'), (.43, '#b8e1f3'), (.57, '#e4f1f7'), (.71, '#eaf4f9'), (.86, '#f3f9fb'), (1, '#fafdfe')],
              0, 0, 0, 141, units='userSpaceOnUse')
    foot = lin([(0, '#f9fcfe'), (.2, '#f0f8fc'), (.46, '#e1f2f8'), (.73, '#d3ebf5'), (.86, '#cde9f4'), (1, '#c9e7f3')],
               0, 512, 0, 661, units='userSpaceOnUse')
    shaft = lin([(0, '#ffffff', .32), (1, '#ffffff', 0)], 0, 0, 0, 1)
    d += [sky[1], foot[1], shaft[1]]
    b = '<rect width="294" height="661" fill="#ffffff"/>'
    b += f'<rect width="294" height="141" fill="url(#{sky[0]})"/>'
    # the soft light sweeping across the sky
    d.append('<filter id="shafts" x="-20%" y="-40%" width="140%" height="180%"><feGaussianBlur stdDeviation="3.5"/></filter>')
    b += f'<g filter="url(#shafts)"><path d="M14 0 Q48 30 96 40 L196 40 Q214 18 206 0 Z" fill="url(#{shaft[0]})"/>'
    b += f'<path d="M294 9 Q244 17 206 52 L294 52 Z" fill="url(#{shaft[0]})"/></g>'
    b += f'<rect y="512" width="294" height="149" fill="url(#{foot[0]})"/>'
    # the thin divider between the two links at the bottom
    b += '<rect x="114" y="637" width="1" height="12" fill="#cee9e3"/><rect x="115" y="637" width="1" height="12" fill="#c6c1d3"/>'
    fg, (px, py, pw, ph) = frame(d, 89, 21, 114, 114, 8, 'plain', r=9, bulge=1.6)
    b += fg + picture(d, px, py, pw, ph, 'grey')
    b += help_icon(d, 265, 108) + menu_arrow(278, 107)
    return svg(w, h, d, b)

# The header sky, as the contact list's stretch column shows it (contact-header-mid).
HEADER_SKY = [(0, '#3193c1'), (.024, '#38a9de'), (.047, '#3bb2ea'), (.071, '#3bb2ea'), (.094, '#48b7eb'),
              (.213, '#63c1ed'), (.307, '#7fcbef'), (.425, '#a8daf2'), (.52, '#c8e6f4'), (.614, '#dfeff6'),
              (.709, '#e5f2f7'), (.85, '#ecf5f9'), (1, '#f2f8fb')]

def add_contact_icon(defs, x, y):
    """A grey shaded bust with a bright green plus over its lower right, top-left (x, y), about 16x16."""
    head = rad([(0, '#ffffff'), (.5, '#d6dbdf'), (1, '#8e979e')], cx=.38, cy=.32, r=.75)
    body = rad([(0, '#f4f6f7'), (.55, '#bcc4ca'), (1, '#7f8a92')], cx=.35, cy=.2, r=.9)
    plus = lin([(0, '#b9ff8e'), (.5, '#5fe02a'), (1, '#33b80e')])
    defs += [head[1], body[1], plus[1]]
    g = (f'<path d="M{x + .8} {y + 14.6} L{x + .8} {y + 10.4} C{x + .8} {y + 7.4} {x + 2.6} {y + 6.2} {x + 5.2} {y + 6.2} '
         f'C{x + 7.8} {y + 6.2} {x + 9.6} {y + 7.4} {x + 9.6} {y + 10.4} L{x + 9.6} {y + 14.6} Z" fill="url(#{body[0]})" stroke="#8a949b" stroke-width=".4"/>')
    g += f'<circle cx="{x + 5.2}" cy="{y + 3.2}" r="2.9" fill="url(#{head[0]})" stroke="#8a949b" stroke-width=".4"/>'
    c = f'M{x + 9.3} {y + 6.2} h3 v3.4 h3.4 v3 h-3.4 v3.4 h-3 v-3.4 h-3.4 v-3 h3.4 Z'
    g += f'<path d="{c}" fill="url(#{plus[0]})" stroke="#2c9a10" stroke-width=".6" stroke-linejoin="round"/>'
    g += f'<path d="M9.9 6.8" fill="none"/>'
    return g

def layout_icon(defs, x, y):
    """Two little colour photos with lines of text beside them (the contact list layout button)."""
    ink = '#7d8fa0'
    sky = lin([(0, '#d8f0fb'), (.5, '#8fd0f0'), (.55, '#4f9a5a'), (1, '#2f7a3a')])
    snap = lin([(0, '#3a4a8a'), (.5, '#c84a8a'), (1, '#f0a030')], 0, 0, 1, 1)
    defs += [sky[1], snap[1]]
    g = f'<rect x="{x + .5}" y="{y + .5}" width="5.6" height="4.6" fill="url(#{sky[0]})" stroke="{ink}" stroke-width=".7"/>'
    g += f'<rect x="{x + .5}" y="{y + 7.5}" width="5.6" height="4.6" fill="url(#{snap[0]})" stroke="{ink}" stroke-width=".7"/>'
    for k in (0, 7):
        for j in range(3):
            g += f'<rect x="{x + 9}" y="{y + k + .3 + j * 1.9}" width="3.6" height=".8" fill="#8a9aa8"/>'
    return g

def menu_icon(defs, x, y):
    """A small window listing rows, one highlighted, with a pointer over it (the main menu button)."""
    win = lin([(0, '#ffffff'), (1, '#e9eef1')])
    row = lin([(0, '#d8f1fd'), (1, '#7cc6ee')])
    defs += [win[1], row[1]]
    ink = '#8a9399'
    g = f'<rect x="{x + .5}" y="{y + .5}" width="8.5" height="2.2" rx=".4" fill="#c2c8cc" stroke="{ink}" stroke-width=".6"/>'
    g += f'<rect x="{x + 1.3}" y="{y + 2.6}" width="10" height="9.6" fill="url(#{win[0]})" stroke="{ink}" stroke-width=".6"/>'
    g += f'<rect x="{x + 2.4}" y="{y + 4}" width="7.6" height=".7" fill="#c3ccd3"/>'
    g += f'<rect x="{x + 1.9}" y="{y + 5.4}" width="8.8" height="2" fill="url(#{row[0]})"/><rect x="{x + 2.6}" y="{y + 6.1}" width="5" height=".6" fill="#2f7fc0"/>'
    g += f'<rect x="{x + 2.4}" y="{y + 8.6}" width="7.6" height=".7" fill="#c3ccd3"/><rect x="{x + 2.4}" y="{y + 10.2}" width="6" height=".7" fill="#c3ccd3"/>'
    g += (f'<path d="M{x + 9.2} {y + 7.6} L{x + 9.4} {y + 16.6} L{x + 12} {y + 14.6} L{x + 15.6} {y + 14.2} Z" '
          f'fill="#ffffff" stroke="#59636b" stroke-width=".6" stroke-linejoin="round"/>')
    return g

def mail_icon(defs, x, y):
    """The stacked, tilted envelopes (green, orange, blue) with the gold swoosh, top-left (x, y), about 34x28."""
    green = lin([(0, '#b8e08e'), (1, '#6fae44')])
    orange = lin([(0, '#ffd09a'), (.5, '#fbab58'), (1, '#f08a1a')])
    front = lin([(0, '#cfeafc'), (.55, '#e8f6fe'), (1, '#a9d6f6')], 0, 0, 1, 1)
    swoosh = lin([(0, '#ffd666'), (.6, '#f8b632'), (1, '#f39a1a')], 0, 0, 1, 0)
    defs += [green[1], orange[1], front[1], swoosh[1]]
    cx, cy = x + 20, y + 14
    g = f'<g transform="rotate(8 {cx} {cy})"><rect x="{x + 13}" y="{y + 1.5}" width="20" height="18" rx="1" fill="url(#{green[0]})" stroke="#5f9a3a" stroke-width=".7"/></g>'
    g += f'<g transform="rotate(6 {cx} {cy})"><rect x="{x + 10.5}" y="{y + 5}" width="21" height="17" rx="1" fill="url(#{orange[0]})" stroke="#e5800f" stroke-width=".7"/></g>'
    g += f'<g transform="rotate(4 {cx} {cy})"><rect x="{x + 8}" y="{y + 9}" width="21" height="17" rx=".6" fill="url(#{front[0]})" stroke="#4a9ae0" stroke-width=".7"/>'
    g += f'<rect x="{x + 23}" y="{y + 11.6}" width="3.6" height="2.6" rx=".4" fill="#e0402a"/><rect x="{x + 23.6}" y="{y + 12.2}" width="2.4" height="1.4" fill="#8a7a20" fill-opacity=".5"/>'
    g += f'<path d="M{x + 17.6} {y + 12} H{x + 22} M{x + 17.6} {y + 13.6} H{x + 22}" stroke="#7d93a8" stroke-width=".55"/>'
    g += f'<rect x="{x + 13}" y="{y + 16.4}" width="12" height="4.4" fill="#ffffff"/></g>'
    g += (f'<path d="M{x} {y + 23.6} C{x + 5} {y + 28.6} {x + 13} {y + 27.2} {x + 21} {y + 24.2} C{x + 27} {y + 22} {x + 31.5} {y + 21.4} {x + 35} {y + 24.4} '
          f'C{x + 32.5} {y + 19.2} {x + 26.5} {y + 19} {x + 20.4} {y + 21.4} C{x + 12.6} {y + 24.4} {x + 5.4} {y + 26.2} {x} {y + 23.6} Z" fill="url(#{swoosh[0]})"/>')
    return g

def header(kind):
    def draw(w, h):
        d = []
        sky = lin(HEADER_SKY, 0, 0, 0, 127, units='userSpaceOnUse')
        # the light in the sky peaks round x 185 and is gone by x 260, so the art's last column
        # matches contact-header-mid and the header can be stretched without a seam
        glow = rad([(0, '#ffffff', .6), (.55, '#ffffff', .28), (1, '#ffffff', 0)], cx=185, cy=16, r=78, units='userSpaceOnUse',
                   transform='translate(185 16) scale(1 .62) translate(-185 -16)')
        line = lin([(0, '#ffffff', 0), (.06, '#ffffff'), (.9, '#ffffff'), (1, '#ffffff', 0)], 0, 0, 1, 0)
        shade = lin([(0, '#b8cbda', 0), (.06, '#b8cbda'), (.9, '#b8cbda'), (1, '#b8cbda', 0)], 0, 0, 1, 0)
        field = lin([(0, '#e2e8eb'), (.2, '#f2f8fb'), (1, '#f6fafc')])
        d += [sky[1], glow[1], line[1], shade[1], field[1]]
        b = f'<rect width="{w}" height="{h}" fill="url(#{sky[0]})"/>'
        b += f'<rect width="{w}" height="80" fill="url(#{glow[0]})"/>'
        # faint towers on the skyline
        d.append('<filter id="haze" x="-30%" y="-30%" width="160%" height="160%"><feGaussianBlur stdDeviation="3"/></filter>')
        b += '<g filter="url(#haze)">'
        for tx, ty, tw in ((84, 30, 34), (120, 20, 14), (150, 34, 40), (205, 26, 24), (232, 40, 30)):
            b += f'<rect x="{tx}" y="{ty}" width="{tw}" height="{80 - ty}" fill="#ffffff" fill-opacity=".07"/>'
        b += '</g>'
        b += f'<rect x="8" y="80" width="278" height="1" fill="url(#{line[0]})"/>'
        b += f'<rect x="8" y="81" width="278" height="1" fill="url(#{shade[0]})" fill-opacity=".6"/>'
        # the search box and its magnifier
        b += rr(14.5, 86.5, 176, 29, 2, fill=f'url(#{field[0]})', stroke='#bbc8d9')
        b += ('<circle cx="178" cy="99.5" r="3.6" fill="none" stroke="#aab7c3" stroke-width="1.3"/>'
              '<path d="M175.4 102.2 L171.6 106" stroke="#aab7c3" stroke-width="1.8" stroke-linecap="round"/>')
        b += add_contact_icon(d, 199.5, 92.5) + menu_arrow(221, 100)
        b += layout_icon(d, 237, 94)
        b += menu_icon(d, 258.5, 92.5) + menu_arrow(280, 100)
        b += mail_icon(d, 253, 43)
        fg, (px, py, pw, ph) = frame(d, 13, 8, 58, 58, 4, kind, r=6.5, glow_px=4, bulge=0, style='header')
        b += fg + picture(d, px, py, pw, ph, 'deep')
        return svg(w, h, d, b)
    return draw

art('contact-header', 294, 127)(header('online'))
for _k in ('busy', 'away', 'offline'):
    art(f'contact-header-{_k}', 294, 127)(header(_k))
