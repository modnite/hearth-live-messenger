#!/usr/bin/env python3
"""Draws the made-up people, pictures and photos used in the website screenshots. Writes art/*.svg; render.js makes the PNGs."""
import os
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "art")

def save(name, w, h, body):
    with open(os.path.join(OUT, name + ".svg"), "w") as f:
        f.write(f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">{body}</svg>\n')

def grad(i, a, b): return f'<linearGradient id="{i}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{a}"/><stop offset="1" stop-color="{b}"/></linearGradient>'

# --- display pictures, 256 x 256
save("mira", 256, 256, grad("a", "#ffd9a8", "#ff9d7a") + '<rect width="256" height="256" fill="url(#a)"/><circle cx="128" cy="112" r="46" fill="#fff3d6"/><path d="M0 178c40-34 72-34 112-8s88 22 144-18v104H0z" fill="#8a5a83"/><path d="M0 210c50-26 96-18 134 0s80 14 122-10v56H0z" fill="#5b3b6b"/>')
save("jonas", 256, 256, grad("a", "#a9dcf5", "#e7f6fb") + '<rect width="256" height="256" fill="url(#a)"/><path d="M-10 220 92 70l62 92 30-38 90 96v46H-10z" fill="#5d86a3"/><path d="m92 70 30 45-16 12-14-12-15 14-14-17z" fill="#fff"/><path d="M0 206c60-22 170-22 256 0v50H0z" fill="#3f7d58"/><path d="m44 214 16-46 16 46zm130 6 18-54 18 54zm-86 8 12-36 12 36z" fill="#285c40"/>')
petals = "".join(f'<ellipse cx="128" cy="74" rx="27" ry="42" transform="rotate({a} 128 128)" fill="#ff8fb0"/>' for a in range(0, 360, 60))
save("priya", 256, 256, grad("a", "#cfeccb", "#8ec99a") + f'<rect width="256" height="256" fill="url(#a)"/><path d="M128 150v120" stroke="#3c7d4e" stroke-width="10"/>{petals}<circle cx="128" cy="128" r="27" fill="#ffd65c"/>')
save("sam", 256, 256, grad("a", "#0f3a5c", "#2a6d94") + '<rect width="256" height="256" fill="url(#a)"/><circle cx="184" cy="62" r="24" fill="#f6efcf"/><g fill="#fff"><circle cx="50" cy="44" r="3"/><circle cx="96" cy="76" r="2.500"/><circle cx="126" cy="34" r="3"/><circle cx="224" cy="112" r="2.500"/></g><path d="M0 170c30-24 54-24 84 0s54 24 86 0 56-24 86 0v86H0z" fill="#56b1d6"/><path d="M0 204c30-20 54-20 84 0s54 20 86 0 56-20 86 0v52H0z" fill="#8fd6ec"/>')
save("lee", 256, 256, '<rect width="256" height="256" fill="#f3c65b"/><path d="M64 60l34 34h60l34-34 8 92a72 72 0 0 1-144 0z" fill="#3b3f4a"/><circle cx="100" cy="140" r="13" fill="#d9f07a"/><circle cx="156" cy="140" r="13" fill="#d9f07a"/><ellipse cx="100" cy="140" rx="4" ry="11"/><ellipse cx="156" cy="140" rx="4" ry="11"/><path d="M120 166h16l-8 9z" fill="#f59fae"/><path d="M128 175q-10 14-22 6m22-6q10 14 22 6" stroke="#aeb4c2" stroke-width="4" fill="none"/>')
save("weekend", 256, 256, grad("a", "#f9d27a", "#f4a15d") + '<rect width="256" height="256" fill="url(#a)"/><path d="M0 190h256v66H0z" fill="#55753e"/><path d="M128 66 38 204h180z" fill="#2f93c4"/><path d="M128 66 38 204h62z" fill="#58b3dc"/><path d="M128 104 98 204h60z" fill="#173f57"/><path d="m116 66 12-16 12 16" stroke="#6d4a2f" stroke-width="7" fill="none"/>')
save("bookclub", 256, 256, '<rect width="256" height="256" fill="#d8cdea"/><rect x="50" y="168" width="156" height="34" rx="5" fill="#8a5ab8"/><rect x="62" y="132" width="140" height="34" rx="5" fill="#e2725b"/><rect x="46" y="96" width="150" height="34" rx="5" fill="#3d8b8b"/><path d="M66 113h90M80 149h84M70 185h96" stroke="#fff" stroke-opacity=".7" stroke-width="6"/><path d="M150 96V60h26v36l-13-10z" fill="#ffd65c"/>')
save("me", 256, 256, '<rect width="256" height="256" fill="#d7e6f0"/><circle cx="128" cy="128" r="78" fill="#fff"/><path d="M78 128h84v22a42 42 0 0 1-84 0z" fill="#1f4f6e"/><path d="M162 134h12a16 16 0 0 1 0 32h-14" fill="none" stroke="#1f4f6e" stroke-width="10"/><path d="M104 114c-8-12 8-16 0-30m30 30c-8-12 8-16 0-30" stroke="#f2781e" stroke-width="8" fill="none" stroke-linecap="round"/>')

# --- a photo sent in a chat, 1200 x 800
pines = "".join(f'<path d="M{x} {y}l{s*.42:.0f} {s}h-{s*.84:.0f}z" fill="{c}"/>' for x, y, s, c in [(90, 430, 210, "#1f4d43"), (190, 480, 170, "#28604f"), (300, 450, 190, "#1f4d43"), (960, 440, 210, "#1f4d43"), (1080, 470, 190, "#28604f"), (1160, 420, 230, "#1f4d43"), (860, 500, 130, "#28604f")])
save("lake", 1200, 800, grad("a", "#7cc0e8", "#fbe6c9") + grad("b", "#8fc7de", "#3f86a6") + f'<rect width="1200" height="800" fill="url(#a)"/><circle cx="820" cy="190" r="56" fill="#fff6dc"/><path d="M0 470 210 250l120 110 190-220 210 240 130-110 340 230v130H0z" fill="#7a97b5"/><path d="m520 140 74 85-40 26-34-24-32 28-30-46z" fill="#fff"/><path d="M0 520 240 380l260 120 260-90 440 130v90H0z" fill="#4d7a78"/>{pines}<rect y="600" width="1200" height="200" fill="url(#b)"/><path d="M0 604h1200" stroke="#e9f5f8" stroke-opacity=".6" stroke-width="5"/><path d="M430 690h190m-90 34h240m-520-6h110" stroke="#fff" stroke-opacity=".45" stroke-width="6" stroke-linecap="round"/><path d="M700 672c60 26 160 26 220 0l-24 40H724z" fill="#c8452f"/>')

# the same lake closer up, with the canoe where the photo editor's test draws its circle
with open(os.path.join(OUT, "lake.svg")) as f:
    near = f.read().replace('<rect y="600" width="1200" height="200"', '<rect y="600" width="1200" height="480"').replace('width="1200" height="800" viewBox="0 0 1200 800"', 'width="1600" height="1200" viewBox="207 388 900 675"')
with open(os.path.join(OUT, "canoe.svg"), "w") as f:
    f.write(near)

# --- call video, 1280 x 720: a person in a room
def person(name, wall, wall2, extra, skin, shade, hair, hairfront, shirt, more="", blur=False):
    room = f'<rect x="-60" y="-60" width="1400" height="840" fill="url(#a)"/>{extra}'
    if blur:  # as the call's own background blur shows it: the room blurred, the person sharp
        room = f'<filter id="b"><feGaussianBlur stdDeviation="26"/></filter><g filter="url(#b)">{room}</g>'
    save(name, 1280, 720, grad("a", wall, wall2) + f'''{room}
{hair}<path d="M330 720c8-120 90-176 220-190h180c130 14 212 70 220 190z" fill="{shirt}"/>
<path d="M570 440h140v106c-30 44-110 44-140 0z" fill="{shade}"/>
<ellipse cx="500" cy="340" rx="24" ry="36" fill="{shade}"/><ellipse cx="780" cy="340" rx="24" ry="36" fill="{shade}"/>
<rect x="500" y="150" width="280" height="350" rx="138" fill="{skin}"/>
<ellipse cx="582" cy="330" rx="14" ry="17" fill="#2b2420"/><ellipse cx="698" cy="330" rx="14" ry="17" fill="#2b2420"/>
<path d="M556 288q26-16 52-2m64 0q26-14 52 2" stroke="#2b2420" stroke-opacity=".75" stroke-width="9" fill="none" stroke-linecap="round"/>
<path d="M640 344q-12 34 6 38" stroke="{shade}" stroke-width="9" fill="none" stroke-linecap="round"/>
<path d="M590 414q50 46 100 0z" fill="#fff" stroke="#9b4a43" stroke-width="7" stroke-linejoin="round"/>{hairfront}{more}''')

shelf = '<g><rect x="60" y="250" width="300" height="14" fill="#a9764b"/><rect x="80" y="150" width="34" height="100" fill="#e2725b"/><rect x="118" y="168" width="28" height="82" fill="#3d8b8b"/><rect x="150" y="140" width="38" height="110" fill="#f0b94f"/><rect x="250" y="190" width="60" height="60" rx="8" fill="#fff"/><path d="M280 190c-40-30-30-70-6-80 0 30 10 40 6 80zm0 0c30-20 40-50 26-70-16 14-24 40-26 70z" fill="#4c9a63"/></g>'
window = '<g><rect x="920" y="90" width="270" height="330" rx="8" fill="#fff"/><rect x="938" y="108" width="234" height="294" fill="#bfe4f5"/><path d="M938 330c60-40 150-40 234 0v72H938z" fill="#7dbb86"/><path d="M1055 108v294M938 250h234" stroke="#fff" stroke-width="12"/></g>'
lamp = '<g><path d="M1050 720V330" stroke="#5a4a42" stroke-width="12"/><path d="m960 330 50-130h80l50 130z" fill="#ffd98a"/><circle cx="1050" cy="330" r="170" fill="#ffe9b8" opacity=".25"/></g>'
frame = '<g><rect x="90" y="110" width="220" height="170" fill="#fff"/><rect x="106" y="126" width="188" height="138" fill="#8fd0ee"/><path d="m106 264 60-80 40 44 30-26 58 62z" fill="#3f7d58"/></g>'
person("cam-mira", "#f3e3cf", "#e2c5a4", shelf + window, "#f0bd95", "#d99e76", '<path d="M470 560c-40-120-40-420 170-440s220 300 176 440z" fill="#7a3b22"/>', '<path d="M494 330c0-150 90-200 160-196 90 6 132 80 132 196-30-30-50-70-60-110-50 40-150 50-180 40-16 20-32 40-52 70z" fill="#8a4526"/>', "#2f93c4")
person("cam-jonas", "#c9d8dd", "#93abb5", frame + lamp, "#e3ab7f", "#c98d62", '', '<path d="M490 310c-14-130 40-196 150-196s170 60 150 196c-14-20-22-50-28-80-70 10-160 10-240-4-10 30-20 60-32 84z" fill="#2c2622"/><path d="M510 400c10 120 70 124 130 124s120-4 130-124c-20 24-40 20-60 0-40-16-100-16-140 0-20 20-40 24-60 0z" fill="#2c2622"/><path d="M596 426q44 34 88 0z" fill="#fff"/>', "#4b7a52")
person("cam-priya", "#d9d2ec", "#a99bcf", window.replace("#7dbb86", "#e8a35c") + frame.replace("#3f7d58", "#e2725b"), "#b97a50", "#99613c", '<path d="M476 620c-50-180-40-500 164-500s214 320 164 500z" fill="#1f1a1e"/>', '<path d="M496 320c4-130 60-190 144-190v0c-20 80-80 150-144 190zm288 0c-4-130-60-190-144-190 20 80 80 150 144 190z" fill="#1f1a1e"/>', "#e0a02e", '<g fill="none" stroke="#33404a" stroke-width="9"><circle cx="582" cy="332" r="44"/><circle cx="698" cy="332" r="44"/><path d="M626 326q14-8 28 0"/></g>')
person("cam-me", "#bcd9cf", "#7fb0a4", shelf.replace("#e2725b", "#2f93c4") + lamp, "#f4cba6", "#dba67c", '', '<path d="M492 300c-20-120 60-190 150-184 120-20 170 80 146 184-20-20-30-50-34-70-60 20-120-10-140-30-20 50-80 60-122 100z" fill="#d9a441"/>', "#44506b", blur=True)
