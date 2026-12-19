CSS = """
body{margin:0}
.ph{width:390px;height:844px;border-radius:34px;overflow:hidden;display:flex;flex-direction:column;background:#fff;color:#333;font:14px/1.35 'Segoe UI',system-ui,sans-serif;box-shadow:0 10px 30px rgba(0,0,0,.3);position:relative;flex:none}
.cap{font:600 15px 'Segoe UI',system-ui,sans-serif;color:#1b3c5a}
.n{font:12.5px/1.5 'Segoe UI',system-ui,sans-serif;color:#3b4a57}
.sky{background:linear-gradient(180deg,#349ccd 0,#8fd0ee 90px,#e8f5fb 170px,#fff 260px)}
.bar{background:linear-gradient(#49a9d6,#2f93c4);color:#fff;padding:14px 16px;display:flex;gap:10px;align-items:center;flex:none}
.sec{padding:10px 16px 3px;color:#355a88;font-size:16px;display:flex;gap:6px;align-items:baseline;flex:none}
.sec i{font-style:normal;font-size:12px;color:#777}
.r{height:36px;display:flex;align-items:center;gap:10px;padding:0 16px 0 26px;flex:none}
.r.sel{background:linear-gradient(#f7fcfe,#d6f0fd);outline:1px solid #9adffe;outline-offset:-1px}
.p{width:10px;height:10px;border-radius:2px;flex:none;display:inline-block}
.tile{border:3px solid #4cc04c;border-radius:8px;box-shadow:0 1px 4px rgba(0,0,0,.3),inset 0 0 0 1px rgba(255,255,255,.6);flex:none}
.tile.off{border-color:#c5ccd2}
.nav{margin-top:auto;display:flex;justify-content:space-around;padding:10px 8px 20px;background:linear-gradient(#fff,#dbeef7);color:#355a88;font-size:12.5px;font-weight:600;border-top:1px solid #cfe3ef;flex:none}
.nav span{text-align:center;padding:2px 14px;border-radius:12px}.nav .on{background:#bfe4f5;color:#0a4a6b}
.wall{flex:1;padding:10px 12px;display:flex;flex-direction:column;gap:6px;background:linear-gradient(#eaf5fb,#fff 40%);overflow:hidden;min-height:0}
.who{font-size:11.5px;color:#556b7d;margin:4px 4px 0}
.bi{align-self:flex-start;background:#fff;border:1px solid #cfe3ef;border-radius:18px 18px 18px 5px;padding:8px 13px;max-width:78%;box-shadow:0 1px 2px rgba(47,147,196,.12)}
.bo{align-self:flex-end;background:linear-gradient(#a6e0f7,#5db6df);border:1px solid #4da6d0;color:#06324a;border-radius:18px 18px 5px 18px;padding:8px 13px;max-width:78%}
.rx{font-size:11px;background:#eaf5fb;border:1px solid #cfe3ef;border-radius:9px;padding:0 6px;margin-left:4px;color:#355a88}
.rep{font-size:12px;border-left:3px solid #49a9d6;padding-left:7px;color:#52687a;margin-bottom:3px}
.sysl{text-align:center;font-size:12px;color:#2f6fa6;border-top:1px solid #d3e3ec;padding-top:6px;margin:4px 30px 0}
.comp{background:linear-gradient(#f9fcfe,#e3f2f8);border-top:1px solid #cfe3ef;padding:8px 12px 12px;display:flex;flex-direction:column;gap:7px;flex:none}
.inp{border:1px solid #9cc7dc;background:#f6fcff;border-radius:20px 20px 20px 6px;padding:10px 14px;color:#7d8d99}
.tb{display:flex;gap:16px;color:#355a88;font-size:12.5px;align-items:center}
.go{margin-left:auto;background:linear-gradient(#e8f7ff,#9fd9f3);border:1px solid #4da6d0;border-radius:15px;padding:5px 16px;font-weight:600;color:#0a4a6b}
.card{border:1px solid #d8e8f0;border-radius:10px;background:#fff;padding:11px 13px;display:flex;flex-direction:column;gap:7px;flex:none}
.in{height:36px;border:1px solid #8fb6cc;background:#fff;border-radius:5px;padding:8px 10px;box-sizing:border-box;color:#6d6d6d;flex:none}
.btn{border:1px solid #707070;border-radius:15px;background:linear-gradient(#f6f6f6,#d8d8d8);padding:5px 16px;font-weight:600;display:inline-block;white-space:nowrap}
.btn.p1{border-color:#4da6d0;background:linear-gradient(#e8f7ff,#9fd9f3);color:#0a4a6b}
.btn.dg{color:#a33;border-color:#c98;}
.cb{width:15px;height:15px;border:1px solid #707070;background:#fff;display:inline-block;flex:none}.cb.on{background:#349ccd;border-color:#1b7aa8}
.tg{font-size:10.5px;background:#fff0d6;color:#7a4b00;border-radius:8px;padding:1px 7px;margin-left:auto;white-space:nowrap}
.tg.s{background:#e6f2f9;color:#355a88}
.l{display:flex;gap:8px;align-items:center}
.sr{display:flex;gap:12px;align-items:center;padding:10px 16px;border-bottom:1px solid #e3eef4;flex:none}
.sr b{display:block;font-weight:600}.sr span.s{display:block;font-size:12px;color:#6b7b88}
.sw{margin-left:auto;width:38px;height:22px;border-radius:11px;background:#c9d6de;position:relative;flex:none}.sw:after{content:'';position:absolute;top:2px;left:2px;width:18px;height:18px;border-radius:9px;background:#fff}
.sw.on{background:#2f93c4}.sw.on:after{left:18px}
.ic{width:34px;height:34px;border-radius:10px;background:#dbeef7;color:#2f93c4;display:flex;align-items:center;justify-content:center;font-weight:700;font-size:13px;flex:none}
.dim{position:absolute;inset:0;background:rgba(10,30,45,.45)}
.sheet{position:absolute;left:0;right:0;bottom:0;background:#fff;border-radius:22px 22px 0 0;padding:14px 16px 28px;display:flex;flex-direction:column;gap:10px}
.menu{background:#fff;border:1px solid #9bb7c7;border-radius:10px;box-shadow:0 8px 22px rgba(0,0,0,.3);overflow:hidden}.menu div{padding:11px 16px;border-bottom:1px solid #eef3f6}
.chat{display:flex;gap:11px;padding:8px 16px;align-items:center;flex:none}
.chat .t{flex:1;min-width:0}.chat .t b{display:block}.chat .t span{display:block;font-size:12.5px;color:#6b7b88;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.bd{background:#2f93c4;color:#fff;border-radius:10px;min-width:18px;height:18px;text-align:center;font-size:11px;line-height:18px;padding:0 5px;font-weight:600}
.dark{background:#10202b;color:#e8f1f7}
.cbtn{width:56px;height:56px;border-radius:28px;background:#2a3a48;color:#e8f1f7;display:flex;align-items:center;justify-content:center;font-size:11px;flex:none}
.inset{background:repeating-linear-gradient(45deg,rgba(255,140,60,.28) 0 6px,rgba(255,140,60,.1) 6px 12px);font-size:10px;color:#7a3b00;display:flex;align-items:center;justify-content:center;flex:none}
table{border-collapse:collapse;font:13px/1.4 'Segoe UI',system-ui,sans-serif;background:#fff}td,th{border:1px solid #d6e3ec;padding:7px 12px;text-align:left}th{background:#e6f2f9;color:#1b3c5a}
"""
def page(title, w, h, body, extra_css=""):
    return f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>{title}</title>
<script src="./support.js"></script>
</head>
<body>
<x-dc>
<helmet>
<style>{CSS}{extra_css}</style>
</helmet>
{body}
</x-dc>
<script type="text/x-dc" data-dc-script data-props='{{"$preview":{{"width":{w},"height":{h}}}}}'>
class Component extends DCLogic {{
renderVals() {{ return {{}}; }}
}}
</script>
</body>
</html>
"""
def phone(cap, inner, cls="", style=""):
    return f'<div style="display:flex;flex-direction:column;gap:6px"><div class="cap">{cap}</div><div class="ph {cls}" style="{style}">{inner}</div></div>'
def nav(on):
    items=["Chats","Contacts","Settings"]
    return '<div class="nav">'+''.join(f'<span class="{"on" if i==on else ""}">{t}</span>' for i,t in enumerate(items))+'</div>'
def bar(title, right="", back=True):
    return f'<div class="bar">{"<span>‹</span>" if back else ""}<div style="font-size:18px;font-weight:600">{title}</div><span style="margin-left:auto;font-size:13px">{right}</span></div>'
def sr(icon, title, sub, sw=None, tag=None):
    s = '' if sw is None else f'<span class="sw{" on" if sw else ""}"></span>'
    t = '' if tag is None else f'<span class="tg" style="margin-left:0">{tag}</span>'
    return f'<div class="sr"><div class="ic">{icon}</div><div style="flex:1"><b>{title}</b><span class="s">{sub}</span></div>{t}{s}</div>'
def lab(t): return f'<div style="padding:12px 16px 2px;color:#355a88;font-size:12px;font-weight:700;letter-spacing:.06em;text-transform:uppercase;flex:none">{t}</div>'
def tile(sz,color,off=False,extra=""): return f'<div class="tile{" off" if off else ""}" style="width:{sz}px;height:{sz}px;background:{color};{extra}"></div>'
def chat(name,last,time,badge="",color="#6c8ebf",off=False,extra=""):
    b = f'<div class="bd">{badge}</div>' if badge else ''
    return f'<div class="chat">{tile(48,color,off)}<div class="t"><b>{name}{extra}</b><span>{last}</span></div><div style="text-align:right;font-size:11.5px;color:#6b7b88;display:flex;flex-direction:column;gap:4px;align-items:flex-end">{time}{b}</div></div>'
