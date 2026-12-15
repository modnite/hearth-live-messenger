"""The emoticons, in the round glossy style. Each keeps its PNG's size; faces are drawn on a
20x20 grid (centre 10,10, radius 9) and fitted to it."""
import math
from svglib import art, lin, rad, svg, uid

BROWN = '#7e2c14'   # mouths and brows
RIM = '#5a1a10'     # the line round the eyes
PUPIL = '#6a2217'

def ball(defs, colors=('#fff7a0', '#fde23e', '#f8c22a', '#e6a21e'), edge='#cf9016'):
    """The face: a soft glossy ball with no hard outline, as in the Messenger set."""
    g = rad([(0, colors[0]), (.42, colors[1]), (.82, colors[2]), (1, colors[3])], cx=.4, cy=.3, r=.75)
    shine = lin([(0, '#ffffff', .55), (1, '#ffffff', 0)])
    defs += [g[1], shine[1]]
    return (f'<circle cx="10" cy="10" r="9.7" fill="url(#{g[0]})" stroke="{edge}" stroke-width=".4"/>'
            f'<ellipse cx="9.4" cy="4.4" rx="5.4" ry="3" fill="url(#{shine[0]})"/>')

def eye(x, y=7.6, look=(0, .9), h=2.6, pupil=PUPIL):
    """The Messenger eye: a tall white oval with a dark rim, the dark red-brown pupil
    filling its lower half, and a small white glint."""
    cid = uid('e')
    rx = h * .72
    return (f'<clipPath id="{cid}"><ellipse cx="{x}" cy="{y}" rx="{rx:.2f}" ry="{h}"/></clipPath>'
            f'<ellipse cx="{x}" cy="{y}" rx="{rx:.2f}" ry="{h}" fill="#ffffff"/>'
            f'<ellipse cx="{x + look[0]:.2f}" cy="{y + look[1]:.2f}" rx="{rx * .82:.2f}" ry="{h * .62:.2f}" fill="{pupil}" clip-path="url(#{cid})"/>'
            f'<ellipse cx="{x}" cy="{y}" rx="{rx:.2f}" ry="{h}" fill="none" stroke="{RIM}" stroke-width=".6"/>'
            f'<circle cx="{x + look[0] + .45:.2f}" cy="{y + look[1] - .1:.2f}" r=".45" fill="#ffffff" fill-opacity=".9"/>')

def eyes(look=(0, .9), y=7.6, h=2.6, pupil=PUPIL):
    return eye(6.5, y, look, h, pupil) + eye(13.5, y, look, h, pupil)

def round_eye(x, y=7.8, r=2.2):
    return (f'<circle cx="{x}" cy="{y}" r="{r}" fill="#ffffff" stroke="{RIM}" stroke-width=".6"/>'
            f'<circle cx="{x}" cy="{y}" r="{r * .38:.2f}" fill="{PUPIL}"/>')

def arc_eye(x, y=8, up=True, w=1.9):
    d = -1.6 if up else 1.6
    return f'<path d="M{x - w} {y + .6} Q{x} {y + .6 + d * 1.6} {x + w} {y + .6}" fill="none" stroke="{RIM}" stroke-width=".9" stroke-linecap="round"/>'

def squint(x, y=7.8, left=True):
    """A squeezed-shut eye: '>' on the left, '<' on the right."""
    k = 1 if left else -1
    return (f'<path d="M{x - 1.6 * k} {y - 1.8} L{x + 1.4 * k} {y} L{x - 1.6 * k} {y + 1.4}" fill="none" stroke="{RIM}" '
            f'stroke-width=".9" stroke-linecap="round" stroke-linejoin="round"/>')

def mouth(d, width=1, fill='none'):
    return f'<path d="{d}" fill="{fill}" stroke="{BROWN}" stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round"/>'

SMILE = 'M5 12.2 Q10 16.4 15 12.2'
FROWN = 'M6 15 Q10 11.6 14 15'
FLAT = 'M7.2 14 L12.8 14'

def brows(angry=True, y=4.2):
    if angry:
        return mouth(f'M4.6 {y} L8.4 {y + 1.6} M15.4 {y} L11.6 {y + 1.6}', 1)
    return mouth(f'M4.8 {y + 1.2} Q6.6 {y - .2} 8.4 {y + .6} M11.6 {y + .6} Q13.4 {y - .2} 15.2 {y + 1.2}', .9)

def fit(w, h, body, size=20):
    s = max(w, h) / size if w >= h else min(w, h) / size
    return f'<g transform="translate({(w - size * s) / 2:.3f} {(h - size * s) / 2:.3f}) scale({s:.4f})">{body}</g>'

def face(n, draw):
    w, h = SIZES[n]
    def f(w, h):
        d = []
        return svg(w, h, d, fit(w, h, draw(d)))
    art(f'emoticons/emo-{n:02d}', w, h)(f)

SIZES = {1: (19, 17), 2: (19, 17), 3: (19, 17), 4: (19, 17), 5: (19, 17), 6: (19, 17), 7: (19, 17), 8: (19, 17), 9: (19, 17),
         10: (19, 17), 11: (19, 17), 12: (19, 19), 13: (16, 18), 14: (19, 19), 15: (19, 19), 16: (19, 19), 17: (18, 18),
         18: (19, 19), 19: (19, 19), 20: (19, 19), 21: (19, 19), 22: (19, 19), 23: (19, 17), 24: (16, 15), 25: (18, 15),
         26: (16, 14), 27: (14, 15), 28: (17, 13), 29: (12, 12), 30: (19, 15), 31: (16, 16), 32: (17, 16), 33: (17, 16),
         34: (18, 25), 35: (17, 12), 36: (16, 12), 37: (17, 9), 38: (9, 11), 39: (17, 11), 40: (11, 9)}

face(1, lambda d: ball(d) + eyes() + mouth(SMILE))
face(2, lambda d: ball(d) + eyes((0, .9), 7, 2.4)
     + mouth('M3.4 10.2 Q10 11.2 16.6 10.2 Q15.4 17.6 10 17.6 Q4.6 17.6 3.4 10.2 Z', .9, '#ffffff')
     + '<path d="M5 12.6 Q10 13.4 15 12.6" fill="none" stroke="#cfe6f4" stroke-width=".7"/>')
face(3, lambda d: ball(d) + squint(6.4, 7.8) + eye(13.5, 7.4, (-.3, .5))
     + mouth('M12 3.6 Q13.8 2.8 15.6 4', .8) + mouth('M4.8 12.6 Q10.4 16.6 15.2 11.4'))
face(4, lambda d: ball(d) + eyes((.2, -.3), 7.2, 2.7)
     + '<ellipse cx="8.6" cy="14.6" rx="1.9" ry="2.5" transform="rotate(20 8.6 14.6)" fill="#ffffff" stroke="' + BROWN + '" stroke-width=".8"/>')
face(5, lambda d: ball(d) + eyes() + mouth('M4.4 12.6 Q9 14.8 13.6 12.4')
     + '<path d="M10.2 13.8 L14.6 11.8 Q17.6 13.6 16.2 16.8 Q14.6 19 12.4 17.2 Z" fill="#f8683a" stroke="#b83a18" stroke-width=".6" stroke-linejoin="round"/>'
     + '<path d="M12.6 13.4 L14.8 16.6" stroke="#c84020" stroke-width=".5"/>')
face(6, lambda d: ball(d) + '<path d="M2.4 6.4 Q10 5.2 17.6 6.4 L16.8 8.4 Q15.2 10.6 12.4 9.4 L11.2 7.8 L8.8 7.8 L7.6 9.4 Q4.8 10.6 3.2 8.4 Z" fill="#1a1a1a"/>'
     + '<path d="M4.2 7 L6.2 7" stroke="#ffffff" stroke-opacity=".6" stroke-width=".7"/>'
     + mouth('M5.4 12 Q10 12.6 14.6 12 Q13.6 15.8 10 15.8 Q6.4 15.8 5.4 12 Z', .8, '#ffffff'))
face(7, lambda d: ball(d, ('#ffb49a', '#f8704e', '#e84a30', '#c83420'), '#b02a18')
     + eyes((0, .6), 8.2, 2.4, '#1f3f9a') + brows(True, 4.2)
     + mouth('M5.8 14.4 Q10 11.8 14.4 13.4 L13.6 15 Q10 14.4 6.4 15.6 Z', .8, '#ffffff'))
face(8, lambda d: ball(d) + eye(6.5, 7.6, (.3, .5)) + squint(13.5, 7.8, False)
     + mouth('M5.4 13.8 Q6.8 12.2 8.2 13.8 T11 13.8 T13.8 13.4'))
face(9, lambda d: ball(d) + eyes((-.4, -.9)) + mouth('M7.8 14.2 L12.2 14.2')
     + '<ellipse cx="3.8" cy="12" rx="2.6" ry="1.9" fill="#f05a3a" fill-opacity=".5"/><ellipse cx="16.2" cy="12" rx="2.6" ry="1.9" fill="#f05a3a" fill-opacity=".5"/>'
     + '<path d="M5.2 10.2 Q4.2 12.4 5.2 13.6 Q6.2 12.4 5.2 10.2 Z" fill="#8fd4fa" stroke="#3a8ad0" stroke-width=".4"/>')
face(10, lambda d: ball(d) + eyes((0, .9)) + mouth(FROWN))
face(11, lambda d: ball(d) + squint(6.6, 6.8) + squint(13.4, 6.8, False)
     + '<path d="M3.6 6.6 Q1.4 10 1.8 12.4 Q2.4 14.4 4.2 14 Q5.8 13.4 5.2 11 Q4.8 9 3.6 6.6 Z" fill="#6a6ae0" stroke="#3a3aa8" stroke-width=".5"/>'
     + '<ellipse cx="11.4" cy="13.6" rx="1.9" ry="1.3" transform="rotate(-25 11.4 13.6)" fill="#ffffff" stroke="' + BROWN + '" stroke-width=".8"/>')
face(12, lambda d: ball(d) + round_eye(6.5) + round_eye(13.5) + brows(False, 3.2) + mouth('M7 13.8 L13 13.8'))
face(13, lambda d: f'<g transform="translate(0 2.2) scale(.9) translate(1.1 0)">{ball(d)}{eyes((.3, -.4))}{mouth(SMILE)}</g>'
     + '<ellipse cx="10" cy="2.4" rx="6.6" ry="1.9" fill="none" stroke="#ffb020" stroke-width="1.3"/>'
     + '<ellipse cx="10" cy="2.1" rx="6.2" ry="1.5" fill="none" stroke="#fff2a0" stroke-width=".5"/>')
face(14, lambda d: ball(d) + eyes((0, .6), 8.6, 2.2) + brows(True, 4.4)
     + '<rect x="5.6" y="12.6" width="8.8" height="3.6" rx="1.2" fill="#ffffff" stroke="' + BROWN + '" stroke-width=".7"/>'
     + '<path d="M5.8 14.4 H14.2 M8 12.8 V16 M10 12.8 V16 M12 12.8 V16" stroke="' + BROWN + '" stroke-width=".45"/>')
face(15, lambda d: ball(d)
     + '<g fill="#ffffff" fill-opacity=".15" stroke="#151515" stroke-width="1.1"><rect x="3.2" y="5" width="5.8" height="4.6" rx="1.6"/><rect x="11" y="5" width="5.8" height="4.6" rx="1.6"/></g>'
     + '<path d="M9 6.6 H11 M3.2 6.4 L.2 5.6 M16.8 6.4 L19.8 5.6" stroke="#151515" stroke-width="1"/>'
     + '<path d="M4.4 12 Q10 18.2 15.6 12" fill="none" stroke="#151515" stroke-width="1.2" stroke-linecap="round"/>')
face(16, lambda d: ball(d, ('#e8ffb0', '#b8e840', '#8cc820', '#5a9a10'), '#4a7a10') + eyes((0, .8)) + brows(False, 3.6)
     + '<ellipse cx="5" cy="13" rx="2.6" ry="1.8" fill="#5ad020" fill-opacity=".55"/>'
     + mouth('M8.4 13.6 Q10.8 12.6 13 14 Q11 15.8 8.4 13.6 Z', .8, '#7a2a08'))
face(17, lambda d: ball(d) + eyes((.6, .8)) + mouth('M7 13 Q10 15.4 12.8 13')
     + '<path d="M2 6.2 L5.6 -1 L9.6 4.2 Z" fill="#b48af0" stroke="#7a52c8" stroke-width=".6" stroke-linejoin="round"/>'
     + '<circle cx="4" cy="3" r=".6" fill="#ffe060"/><circle cx="6.4" cy="2.8" r=".6" fill="#60d0ff"/>'
     + '<path d="M12.4 14.2 L17.6 16.4" stroke="#3a6ae0" stroke-width="1.4" stroke-linecap="round"/><path d="M17.4 16 L19.4 15.2 L18.8 17.6 Z" fill="#e8c020"/>')
face(18, lambda d: ball(d) + mouth('M4.4 6.4 L8.4 7.2 M15.6 6.4 L11.6 7.2', .8) + brows(False, 2.6)
     + '<rect x="6.6" y="10.4" width="6.8" height="6.4" rx="2.2" fill="#ffffff" stroke="' + BROWN + '" stroke-width="1"/>')
face(19, lambda d: ball(d) + eyes((.1, -1.1)) + mouth('M8 14 L12 14'))
face(20, lambda d: ball(d) + eyes((0, .6)) + '<rect x="5" y="12.4" width="10" height="2.6" rx="1" fill="#ffffff" stroke="' + BROWN + '" stroke-width=".7"/>'
     + '<path d="M6 13.7 H14" stroke="#8a8a8a" stroke-width=".9" stroke-dasharray=".7 .7"/>'
     + '<path d="M14.4 12.2 L18.4 11.4 L18.4 15.2 L14.4 14.8 Z" fill="#c0c0c0" stroke="#707070" stroke-width=".5"/>')
face(21, lambda d: f'<g transform="translate(-.4 -.6) scale(.58)">{ball(d)}{eyes((.8, .6))}{mouth("M8 13.6 Q10 15 12 13.6")}</g>'
     + f'<g transform="translate(6.2 6.4) scale(.68)">{ball(d)}{eyes((-.6, -.2))}<ellipse cx="9" cy="14.4" rx="2" ry="2.4" fill="#7a2a08"/><ellipse cx="9" cy="14.6" rx="1" ry="1.2" fill="#ffffff"/></g>')
face(22, lambda d: ball(d) + eyes((0, .6), 8.4, 2.4) + mouth('M3.6 2.6 L8.2 5.2 M16.4 2.6 L11.8 5.2', 1.2) + mouth('M7.4 14 L12.6 14'))
face(23, lambda d: ball(d) + eyes((.8, .2), 7.8, 2.6) + brows(False, 3.4) + mouth('M8 14 Q10 13.6 12 14'))
# ---- things ----
def thing(n, body):
    w, h = SIZES[n]
    art(f'emoticons/emo-{n:02d}', w, h)(lambda w, h, body=body: (lambda d: svg(w, h, d, body(d, w, h)))([]))

HEART = 'M8 14.2 C3 10.6 .6 8 .6 5 C.6 2.6 2.4 .8 4.6 .8 C6.2 .8 7.4 1.8 8 3 C8.6 1.8 9.8 .8 11.4 .8 C13.6 .8 15.4 2.6 15.4 5 C15.4 8 13 10.6 8 14.2 Z'

def heart(d, w, h, broken=False):
    g = rad([(0, '#ffb0a0'), (.5, '#f04030'), (1, '#b01808')], cx=.35, cy=.3, r=.8)
    d.append(g[1])
    body = f'<path d="{HEART}" fill="url(#{g[0]})" stroke="#9a1408" stroke-width=".7" stroke-linejoin="round"/>'
    body += '<ellipse cx="4.6" cy="3.8" rx="2" ry="1.3" fill="#ffffff" fill-opacity=".6" transform="rotate(-30 4.6 3.8)"/>'
    if broken:
        cid = uid('c')
        d.append(f'<clipPath id="{cid}a"><path d="M0 0 H8.6 L7 4 L9 7 L7.4 10 L8.4 15 H0 Z"/></clipPath>'
                 f'<clipPath id="{cid}b"><path d="M9.6 0 H16 V15 H9.4 L8.4 10 L10 7 L8 4 Z"/></clipPath>')
        return (f'<g transform="translate({(w - 17) / 2} {(h - 15) / 2 + .2})"><g clip-path="url(#{cid}a)" transform="translate(-.6 .3) rotate(-4 8 8)">{body}</g>'
                f'<g clip-path="url(#{cid}b)" transform="translate(1.6 0) rotate(5 8 8)">{body}</g></g>')
    return f'<g transform="translate({(w - 16) / 2} {(h - 15) / 2})">{body}</g>'

thing(24, lambda d, w, h: heart(d, w, h))
thing(25, lambda d, w, h: heart(d, w, h, True))

def buddies(d, w, h):
    from avatar import HEAD
    out = ''
    for x, c1, c2, e in ((0, '#bfe4ff', '#3a8ad8', '#1f5a9a'), (5.6, '#c8f6a8', '#3eae2a', '#1f7a14')):
        g = rad([(0, c1), (1, c2)], cx=.4, cy=.3, r=.8)
        d.append(g[1])
        out += (f'<g transform="translate({x} {0 if x == 0 else 1.6})"><circle cx="5" cy="3.4" r="2.8" fill="url(#{g[0]})" stroke="{e}" stroke-width=".6"/>'
                f'<path d="M.6 12.4 C.6 7.4 2.4 6.6 5 6.6 C7.6 6.6 9.4 7.4 9.4 12.4 Z" fill="url(#{g[0]})" stroke="{e}" stroke-width=".6"/></g>')
    return out
thing(26, buddies)

def cat(d, w, h):
    return ('<path d="M1.4 14 C.4 9 1 6 2.4 4 L1.8 .6 L5.4 2.8 Q7 2.2 8.6 2.8 L12.2 .6 L11.6 4 C13 6 13.6 9 12.6 14 Z" fill="#ffffff" stroke="#2a2a2a" stroke-width=".9" stroke-linejoin="round"/>'
            '<path d="M1.8 .6 L5.4 2.8 Q7 2.2 8.6 2.8 L12.2 .6 L11.6 4 Q12.6 6.4 11.4 8.4 Q10 6.4 7 6.4 Q4 6.4 2.6 8.4 Q1.4 6.4 2.4 4 Z" fill="#7c7c7c"/>'
            '<path d="M2.4 1.6 L4.4 2.9 L2.8 3.8 Z M11.6 1.6 L9.6 2.9 L11.2 3.8 Z" fill="#3a3a3a"/>'
            '<ellipse cx="4.6" cy="8.6" rx="1.7" ry="1.9" fill="#141414"/><ellipse cx="9.4" cy="8.6" rx="1.7" ry="1.9" fill="#141414"/>'
            '<circle cx="5" cy="8.2" r=".45" fill="#ffffff"/><circle cx="9.8" cy="8.2" r=".45" fill="#ffffff"/>'
            '<path d="M6.2 10.8 h1.6 l-.8 1 Z" fill="#e07a8a"/><path d="M7 11.8 Q6 13 5 12.4 M7 11.8 Q8 13 9 12.4 M3.6 11 L.6 10.4 M3.6 12 L.8 12.6 M10.4 11 L13.4 10.4 M10.4 12 L13.2 12.6" fill="none" stroke="#3a3a3a" stroke-width=".5"/>')
thing(27, cat)

def dog(d, w, h):
    g = rad([(0, '#ffe080'), (1, '#e0a020')], cx=.4, cy=.35, r=.7)
    d.append(g[1])
    return (f'<ellipse cx="8.6" cy="6.6" rx="5.6" ry="5.4" fill="url(#{g[0]})" stroke="#a06a10" stroke-width=".7"/>'
            '<path d="M3.6 2.6 Q.4 3 .6 8.4 Q1.4 10.6 3.4 8.6 Z M13.6 2.6 Q16.8 3 16.4 8.4 Q15.6 10.6 13.6 8.6 Z" fill="#c07a10" stroke="#8a5408" stroke-width=".6"/>'
            '<ellipse cx="6.8" cy="5.4" rx="1.1" ry="1.4" fill="#2a1a08"/><ellipse cx="10.4" cy="5.4" rx="1.1" ry="1.4" fill="#2a1a08"/>'
            '<ellipse cx="8.6" cy="8.8" rx="2.6" ry="2" fill="#fff2c8"/><ellipse cx="8.6" cy="8" rx="1.2" ry=".8" fill="#2a1a08"/>'
            '<path d="M8 10 Q8.6 12.6 9.6 10.4" fill="#f06a7a"/>')
thing(28, dog)

def snail(d, w, h):
    s = rad([(0, '#e8c8a0'), (1, '#8a5a30')], cx=.45, cy=.45, r=.6)
    d.append(s[1])
    return ('<path d="M.4 11.4 Q1 9 3.6 9 L11.4 9.4 Q11.8 11.4 9.6 11.6 Z" fill="#7cc89a" stroke="#3a8a5a" stroke-width=".5"/>'
            f'<circle cx="6.6" cy="5.4" r="4.6" fill="url(#{s[0]})" stroke="#5a3a18" stroke-width=".6"/>'
            '<path d="M6.6 5.4 m-.8 0 a.8 .8 0 1 1 1.6 0 a1.8 1.8 0 1 1 -3.4 -.4 a2.8 2.8 0 1 1 5.6 .2" fill="none" stroke="#5a3a18" stroke-width=".55"/>'
            '<path d="M10.2 9.2 L11 5.6 M11.6 9.4 L12 6.2" stroke="#3a8a5a" stroke-width=".5"/>')
thing(29, snail)

def sheep(d, w, h):
    """The black-faced goat, side on: grey shaggy body, black head, horn and legs."""
    wool = lin([(0, '#d8d8d8'), (1, '#8a8a8a')])
    d.append(wool[1])
    return (f'<path d="M4.4 4.2 Q4.6 2.6 6.4 2.6 L16.4 2.6 Q18.4 2.8 18.4 5 L18.2 8.6 Q18 10 16.4 10 L6.4 10 Q4.4 10 4.4 8.2 Z" '
            f'fill="url(#{wool[0]})" stroke="#111111" stroke-width=".8"/>'
            '<path d="M6.6 5 L8.2 6 M9.6 4.4 L11.4 5.6 M12.8 4.8 L14.6 6 M7.6 7.6 L9.4 8.4 M11.2 7.4 L13 8.4 M14.6 7.2 L16.4 8.2" stroke="#6a6a6a" stroke-width=".5"/>'
            '<path d="M6.4 9.6 V14.6 M8.4 9.8 V14.6 M14 9.8 V14.6 M16.2 9.6 V14.6" stroke="#111111" stroke-width="1.2"/>'
            '<path d="M5.4 3.4 Q3.6 1.4 1.4 2.6 L.6 5.6 Q.8 7.4 2.6 7.2 Q4.8 6.8 5.8 5.2 Z" fill="#111111"/>'
            '<path d="M3.6 2.2 Q4.4 .2 6.4 .6" fill="none" stroke="#111111" stroke-width=".9" stroke-linecap="round"/>'
            '<circle cx="2.4" cy="4.2" r=".5" fill="#ffffff"/>')
thing(30, sheep)

def moon(d, w, h):
    g = lin([(0, '#e8e8ff'), (1, '#8a8ad8')], 0, 0, 1, 1)
    d.append(g[1])
    return (f'<path d="M7.4 .8 C2.4 2 .4 7.2 2.4 11.4 C4.4 15.4 10 16.4 14.6 13 C10 13.4 6.4 10.6 5.8 6.6 C5.4 4.4 6 2.4 7.4 .8 Z" fill="url(#{g[0]})" stroke="#5a5aa8" stroke-width=".7" stroke-linejoin="round"/>'
            '<path d="M3.4 5.8 Q4.2 6.6 5.2 6" fill="none" stroke="#4a4a98" stroke-width=".6" stroke-linecap="round"/>'
            '<path d="M4 10.4 Q5.6 11.8 7.4 11.4" fill="none" stroke="#4a4a98" stroke-width=".6" stroke-linecap="round"/>')
thing(31, moon)

def star(d, w, h):
    g = rad([(0, '#fff8c0'), (.5, '#ffd830'), (1, '#e0a010')], cx=.45, cy=.4, r=.6)
    d.append(g[1])
    pts = []
    for i in range(10):
        r = 7.8 if i % 2 == 0 else 3.4
        a = -math.pi / 2 + i * math.pi / 5
        pts.append(f'{8.5 + r * math.cos(a):.2f} {8.6 + r * math.sin(a):.2f}')
    return f'<path d="M{" L".join(pts)} Z" fill="url(#{g[0]})" stroke="#b07a10" stroke-width=".7" stroke-linejoin="round"/>'
thing(32, star)

def sun(d, w, h):
    g = rad([(0, '#fff8a0'), (.6, '#ffd820'), (1, '#f0a000')], cx=.4, cy=.35, r=.7)
    d.append(g[1])
    rays = ''.join(f'<path d="M{8.5 + 5.4 * math.cos(a):.2f} {8 + 5.4 * math.sin(a):.2f} L{8.5 + 7.8 * math.cos(a):.2f} {8 + 7.8 * math.sin(a):.2f}" stroke="#f04010" stroke-width="1.1" stroke-linecap="round"/>'
                   for a in [k * math.pi / 4 for k in range(8)])
    return rays + f'<circle cx="8.5" cy="8" r="4.6" fill="url(#{g[0]})" stroke="#e09000" stroke-width=".6"/>'
thing(33, sun)

def rainbow(d, w, h):
    cols = ['#f03030', '#f89020', '#f8e020', '#40c040', '#3090f0', '#7040d0']
    out = ''
    for i, c in enumerate(cols):
        r = 8.4 - i * 1.25
        out += f'<path d="M{9 - r} 25 A{r} {r} 0 0 1 {9 + r} 25" fill="none" stroke="{c}" stroke-width="1.3"/>'
    return out
thing(34, rainbow)

def person(d, w, h, hair, shirt, skin='#f0b070'):
    s = lin([(0, shirt[0]), (1, shirt[1])])
    d.append(s[1])
    out = f'<path d="M1 12 C1 8.4 3 7.4 6 7.4 C9 7.4 11 8.4 11 12 Z" fill="url(#{s[0]})" stroke="{shirt[1]}" stroke-width=".5"/>'
    out += f'<circle cx="6" cy="4.2" r="2.9" fill="{skin}" stroke="#a86a30" stroke-width=".4"/>'
    out += f'<path d="M3 4 Q3 .6 6 .8 Q9.2 .6 9 4 Q7.8 2.4 6 2.6 Q4.2 2.4 3 4 Z" fill="{hair}"/>'
    out += f'<rect x="11" y="7.6" width="5.4" height="4" rx=".6" fill="url(#{s[0]})" stroke="{shirt[1]}" stroke-width=".5"/>'
    return out
thing(35, lambda d, w, h: person(d, w, h, '#e8c070', ('#80d080', '#2a8a2a')))
thing(36, lambda d, w, h: person(d, w, h, '#2a1a10', ('#6a9ae0', '#1f4a9a'), '#c07840'))

def lips(d, w, h):
    g = lin([(0, '#ff8a7a'), (1, '#c81a10')])
    d.append(g[1])
    return (f'<path d="M.6 4.6 Q3 .6 6 1.4 Q7.6 2 8.5 2.6 Q9.4 2 11 1.4 Q14 .6 16.4 4.6 Q12.6 8.6 8.5 8.4 Q4.4 8.6 .6 4.6 Z" fill="url(#{g[0]})" stroke="#9a1208" stroke-width=".6"/>'
            '<path d="M1.4 4.6 Q8.5 6 15.6 4.6" fill="none" stroke="#8a0a04" stroke-width=".7"/>'
            '<ellipse cx="11" cy="6.6" rx="2" ry=".6" fill="#ffffff" fill-opacity=".5"/>')
thing(37, lips)

def flower(d, w, h, wilted=False):
    if wilted:
        return ('<path d="M9.6 10.6 V5 Q9.6 1 13 1.2 Q16.2 1.6 15.6 4.6" fill="none" stroke="#3a7a3a" stroke-width=".9"/>'
                '<path d="M11 7 Q13.6 5.6 15.4 7" fill="#5aa04a"/>'
                '<path d="M1 6 Q1.4 3.2 3.6 4 Q5 2.6 6.2 4.4 Q7.6 4.4 7.2 6.8 Q6.6 10.4 4 10.4 Q1.2 10.2 1 6 Z" fill="#b84a2a" stroke="#7a2a14" stroke-width=".5"/>'
                '<path d="M7.2 6.6 Q8.8 6 9.6 7.4" fill="none" stroke="#3a7a3a" stroke-width=".8"/>')
    return ('<path d="M4.5 6 V11 M4.5 9 Q6.6 7.6 8.4 8.4 Q6.6 10 4.5 9.4" fill="#4a9a3a" stroke="#2a6a2a" stroke-width=".7"/>'
            '<path d="M1 2.6 L2.6 .6 L4.5 2 L6.4 .6 L8 2.6 Q8.4 6.4 4.5 6.6 Q.6 6.4 1 2.6 Z" fill="#e8402a" stroke="#9a1a0a" stroke-width=".5"/>'
            '<path d="M4.5 2.2 V5.4" stroke="#b01a0a" stroke-width=".5"/>')
thing(38, lambda d, w, h: flower(d, w, h))
thing(39, lambda d, w, h: flower(d, w, h, True))

def cd(d, w, h):
    g = rad([(0, '#ffffff'), (.4, '#d8e8f8'), (.7, '#f8d8f0'), (1, '#a8c8e8')], cx=.5, cy=.5, r=.5)
    d.append(g[1])
    return (f'<ellipse cx="5.5" cy="4.5" rx="5" ry="4" fill="url(#{g[0]})" stroke="#7a8aa0" stroke-width=".5"/>'
            '<ellipse cx="5.5" cy="4.5" rx="1.4" ry="1.1" fill="#ffffff" stroke="#7a8aa0" stroke-width=".4"/>'
            '<path d="M2.4 3 Q3.6 1.6 5.4 1.4" fill="none" stroke="#ffffff" stroke-width=".7"/>')
thing(40, cd)
