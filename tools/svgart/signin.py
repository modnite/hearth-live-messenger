"""Sign-in screen and contact list basics: fields, button, checkbox, card, status gems."""
from svglib import art, lin, svg, rr

# ---- status gems (the WLM presence squares) ----
GEMS = {
    #           border     ring       fill       band1      band2      bottom
    'online':  ('#438d37', '#99ff00', '#6aff00', '#3ebb00', '#43cb00', '#69ff00'),
    'busy':    ('#b23b3b', '#ffd0ca', '#ffa195', '#fc4b46', '#f4563f', '#f7ae9d'),
    'away':    ('#cc680f', '#ffede0', '#ffd2b2', '#ee8102', '#f8a700', '#ffe698'),
    'offline': ('#758ea4', '#ffffff', '#ffffff', '#b3d6f4', '#cee6fa', '#ffffff'),
}

def gem(x, y, status, defs, shadow=True):
    """An 8x8 gem with its top-left at (x, y), and its soft grey shadow below.
    Drawn as the smooth glossy gem the 8-pixel original stands for: a thin dark rim,
    a bright ring, the two-tone body and a soft shadow, not the pixel steps."""
    border, ring, fill, b1, b2, bottom = GEMS[status]
    out = ''
    if shadow:
        if not any('id="gemshadow"' in d for d in defs):
            defs.append('<filter id="gemshadow" x="-40%" y="-40%" width="180%" height="180%"><feGaussianBlur stdDeviation=".55"/></filter>')
        out += rr(x - .4, y + 1.2, 8.8, 8.2, 2.2, fill='#8c8c8c', extra=' fill-opacity=".55" filter="url(#gemshadow)"')
    gid, g = lin([(0, ring), (.12, fill), (.44, fill), (.52, b1), (.66, b1), (.74, b2), (.84, bottom), (1, bottom)])
    defs.append(g)
    out += rr(x + .3, y + .3, 7.4, 7.4, 1.7, fill=f'url(#{gid})', stroke=border, sw=.6)
    # the bright ring just inside the rim
    out += rr(x + 1.05, y + 1.05, 5.9, 5.9, 1.1, fill='none', stroke=ring, sw=.7, extra=' stroke-opacity=".75"')
    # gloss across the top half
    hid, h = lin([(0, '#ffffff', .7), (1, '#ffffff', .05)])
    defs.append(h)
    out += rr(x + 1.2, y + 1, 5.6, 3, 1, fill=f'url(#{hid})')
    return out

for _st, _y in [('online', 3), ('busy', 2), ('away', 1), ('offline', 0)]:
    def _presence(w, h, st=_st, y=_y):
        d = []
        return svg(w, h, d, gem(2, y, st, d))
    art(f'presence-{_st}', 16, 16)(_presence)

    def _gem(w, h, st=_st):
        d = []
        return svg(w, h, d, gem(2, 1, st, d))
    art(f'gem-{_st}', 12, 12)(_gem)

@art('badge-online', 14, 14)
def badge_online(w, h):
    d = []
    # the badge sits on white with a soft round shadow
    from svglib import rad
    sid, s = rad([(0, '#c8c8c8'), (.55, '#d9d9d9'), (.8, '#f2f2f2'), (1, '#ffffff')], cx=.5, cy=.55, r=.55)
    d.append(s)
    body = f'<rect width="14" height="14" fill="#fff"/><rect x="1" y="1" width="12" height="12" rx="4" fill="url(#{sid})"/>'
    return svg(w, h, d, body + gem(3, 2, 'online', d, shadow=False))

# ---- sign-in fields, button, checkbox, card ----
def field(w, h):
    d = []
    gid, g = lin([(0, '#4380b0'), (.2, '#6396be'), (.6, '#94bedb'), (1, '#b7d9ed')])
    d.append(g)
    body = (rr(.5, .5, w - 1, h - 1, 1.6, stroke=f'url(#{gid})')
            + rr(1.5, 1.5, w - 3, h - 3, .6, stroke='#ffffff', extra=' stroke-opacity=".9"'))
    return svg(w, h, d, body)
art('field-username', 224, 24)(field)
art('field-password', 224, 24)(field)

@art('button-signin', 72, 23)
def button_signin(w, h):
    d = []
    fid, f = lin([(0, '#ececec'), (.45, '#e6e6e6'), (.52, '#dddddd'), (.6, '#d8d8d8'), (1, '#cfcfcf')])
    d.append(f)
    body = (rr(.5, .5, w - 1, h - 1, 2.2, fill='#707070')
            + rr(1, 1, w - 2, h - 2, 1.8, fill='#48d8f8')
            + rr(2, 2, w - 4, h - 4, 1, fill=f'url(#{fid})'))
    return svg(w, h, d, body)

@art('checkbox-unchecked', 13, 13)
def checkbox(w, h):
    d = []
    fid, f = lin([(0, '#b2b9bf'), (.35, '#d6d9dc'), (.7, '#e8e8e8'), (1, '#f0f0f0')], 0, 0, 1, 1)
    d.append(f)
    body = (rr(0, 0, 13, 13, .6, fill='#a9a9a9')
            + '<rect x="1" y="1" width="11" height="11" fill="#f0f0f0"/>'
            + f'<rect x="2" y="2" width="9" height="9" fill="url(#{fid})"/>'
            + '<rect x="2.5" y="2.5" width="8" height="8" fill="none" stroke="#b4bcc1" stroke-opacity=".45"/>')
    return svg(w, h, d, body)

@art('card', 236, 210)
def card(w, h):
    body = (rr(.5, .5, w - 1, h - 1, 2.2, stroke='#d8e8f0')
            + rr(1.5, 1.5, w - 3, h - 3, 1, stroke='#f8f8f8'))
    return svg(w, h, [], body)
