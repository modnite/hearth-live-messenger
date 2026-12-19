from lib import *
SKYHEAD = lambda title, right: f'<div class="sky" style="padding:16px 16px 10px;flex:none;display:flex;flex-direction:column;gap:10px"><div class="l">{tile(50,"#ffa94d")}<div><div style="font-size:19px">b <span style="font-size:12px">(Available) ▾</span></div><div style="font-size:12.5px">Writing the new skin spec ▾</div></div><span style="margin-left:auto;font-size:12px;color:#355a88">{right}</span></div><div style="border:1px solid #8fb6cc;border-radius:16px;background:#fff;padding:8px 14px;color:#6d6d6d;font-size:13px">{title}</div></div>'
fab = '<div style="position:absolute;right:18px;bottom:84px;width:56px;height:56px;border-radius:18px;background:linear-gradient(#49a9d6,#2f93c4);color:#fff;display:flex;align-items:center;justify-content:center;font-size:28px;box-shadow:0 4px 10px rgba(0,0,0,.3)">+</div>'
P=[]
# 1 chats
P.append(phone("1 · Chats tab",
 SKYHEAD("Search chats and messages","Offline? banner here")+
 '<div style="margin:2px 12px 4px;background:#fffbc6;border:1px solid #e8d88a;border-radius:8px;padding:6px 10px;font-size:12.5px;flex:none">Connected to call.cdsrv.com · mirror ready</div>'+
 chat("Weekend plans","jonas: Ridge. Photo attached.","9:43","3","#e0a96d")+
 chat("mira","<span style=\"color:#2f6fa6\">is writing a message…</span>","9:41","2")+
 chat("Ops room","[lock] Encrypted message","Mon","", "#7d8fa3"," <span style=\"font-size:11px;color:#777\">locked</span>")+
 chat("priya","<span style=\"color:#2e9e4f\">In a call · tap to join</span>","Sun","", "#9bc79a")+
 chat("sam","You: Thanks!","Sat","","#d98cb3",True)+
 chat("Book club","noor: See you Thursday","Fri","","#b9a5d6")+
 '<div class="chat" style="color:#355a88;font-weight:600">Archived (2) ›</div>'+fab+nav(0)))
# 2 contacts
P.append(phone("2 · Contacts tab (buddy list)",
 SKYHEAD("Search contacts","Add ＋")+
 '<div style="margin:2px 12px;background:#fffbc6;border:1px solid #e8d88a;border-radius:8px;padding:6px 10px;font-size:12.5px;flex:none">2 contact requests are waiting. <span style="color:#06c">Review</span></div>'+
 '<div class="sec">Available <i>(2)</i></div><div class="r sel"><span class="p" style="background:#3fb53f"></span>mira</div><div class="r"><span class="p" style="background:#3fb53f"></span>jonas <span style="margin-left:auto;color:#2f6fa6;font-size:12px">writing…</span></div>'+
 '<div class="sec">Busy <i>(1)</i></div><div class="r"><span class="p" style="background:#d33"></span>priya <span style="color:#777;font-size:12px">in a call</span></div>'+
 '<div class="sec">Away <i>(1)</i></div><div class="r"><span class="p" style="background:#e9a31a"></span>sam</div>'+
 '<div class="sec">Offline <i>(2)</i></div><div class="r"><span class="p" style="background:#aaa"></span>lee</div><div class="r"><span class="p" style="background:#aaa"></span>noor</div>'+
 '<div class="sec">Requests <i>(2 in · 1 sent)</i></div><div class="r" style="height:44px"><span class="p" style="background:#9bc79a"></span>kai<span class="btn p1" style="margin-left:auto;padding:3px 12px">Accept</span><span class="btn" style="padding:3px 12px">Ignore</span></div>'+
 '<div class="sec" style="font-size:14px">My friend code <i>K7Q-4MX · Copy · New code</i></div>'+nav(1)))
# 3 chat
P.append(phone("3 · Direct chat (encrypted)",
 '<div class="sky" style="height:118px;flex:none;padding:10px 14px;display:flex;gap:12px;align-items:center;position:relative"><span style="position:absolute;left:10px;top:6px;color:#fff">‹</span>'+tile(76,"#6c8ebf","",";margin-left:14px")+'<div><div style="font-size:18px;color:#1b3c5a">mira <span style="font-size:12px">(Available)</span></div><div style="font-size:12px;color:#355a88">[lock] End-to-end encrypted</div></div><span style="margin-left:auto;color:#355a88;font-size:12px;align-self:flex-start;padding-top:18px">Nudge · Voice · Video</span></div>'+
 '<div class="wall"><div class="who">mira says:</div><div class="bi">Which trail are we doing? <span class="rx">+1 1</span></div>'+
 '<div class="who" style="align-self:flex-end">You say:</div><div class="bo">Ridge loop, I think.<div style="font-size:10.5px;text-align:right;opacity:.7">9:40 ✓✓</div></div>'+
 '<div class="sysl">mira just sent you a nudge.</div>'+
 '<div class="who">mira says:</div><div class="bi"><div class="rep">You: Ridge loop, I think.</div>Perfect. Map attached.<div style="margin-top:5px;height:90px;width:190px;border-radius:10px;background:linear-gradient(135deg,#bfe0c8,#8fb89e)"></div></div>'+
 '<div style="font-size:11px;color:#8a8a8a;margin:2px 4px">Last message received at 9:43 AM</div><div style="margin-top:auto;font-size:12.5px;color:#2f6fa6">mira is writing a message…</div>'+
 '</div>'+
 '<div class="comp"><div class="inp">Message</div><div class="tb"><span>☺</span><span>Sticker</span><span>＋ Attach (nudge too)</span><span>Mic</span><span class="go">Send</span></div></div>'))
# 4 attach
P.append(phone("4 · Attach and send",
 bar("mira")+'<div class="wall"><div class="who">mira says:</div><div class="bi">Send me a photo?</div></div><div class="dim" style="top:51px"></div>'+
 '<div class="sheet"><div style="width:40px;height:4px;border-radius:2px;background:#cfd9e0;align-self:center"></div>'+
 '<div style="display:grid;grid-template-columns:repeat(4,1fr);gap:14px;text-align:center;font-size:12px">'+
 ''.join(f'<div><div class="ic" style="width:52px;height:52px;margin:0 auto 4px;border-radius:16px">{i}</div>{t}</div>' for i,t in [("Pic","Photos and videos"),("Cam","Take a photo"),("Rec","Record a video"),("File","File"),("Mic","Voice note"),("Nudge","Nudge"),("GIF","GIFs"),("Stk","Stickers")])+
 '</div><div class="card"><div class="l"><b style="color:#355a88">Preview before sending</b><span class="tg s">per photo</span></div><div class="l"><span class="btn p1">HD</span><span class="btn">Standard</span><span style="color:#6b7b88;font-size:12px">Default follows Settings › Chats and calls</span></div><div class="in">Add a caption…</div><div class="n">One file per message, up to 200 MB. Reorder before sending.</div></div></div>'))
# 5 message actions / select
P.append(phone("5 · Message actions and multi-select",
 '<div class="bar"><span>✕</span><b style="font-size:17px">1 selected</b><span style="margin-left:auto;font-size:13px">Reply · Forward · Delete</span></div>'+
 '<div class="wall" style="background:#eaf5fb"><div class="who">mira says:</div><div class="bi">Which trail are we doing?</div><div class="who" style="align-self:flex-end">You say:</div><div class="bo" style="outline:3px solid #ffe27a">Ridge loop, I think.</div></div>'+
 '<div style="position:absolute;top:210px;left:28px;right:28px;display:flex;flex-direction:column;gap:10px"><div class="menu" style="display:flex;justify-content:space-around;padding:10px 6px;border-radius:26px;font-size:15px"><span>+1</span><span>♥</span><span>:D</span><span>:O</span><span>:(</span><span>＋ more</span></div>'+
 '<div class="menu"><div>Reply</div><div>Forward</div><div>Pin to chat</div><div>Edit (your messages)</div><div>Copy text</div><div>Read aloud</div><div>Info · read by mira</div><div style="color:#c0392b;border:0">Delete for everyone</div></div>'+
 '<div class="n" style="background:#fffbe6;border:1px solid #e8d88a;border-radius:8px;padding:7px 10px">Reactions: your six most used emoji. Swipe a message right to reply. Delete is permanent.</div></div>'))
# 6 group details
P.append(phone("6 · Group details",
 bar("Weekend plans","Edit")+
 '<div style="padding:12px 16px;display:flex;gap:14px;align-items:center;background:#e6f2f9;flex:none">'+tile(72,"#e0a96d")+'<div><b style="font-size:17px">Weekend plans</b><div style="font-size:12.5px;color:#52687a">Topic: Trail and food</div><div class="l" style="margin-top:4px"><span class="btn" style="padding:3px 12px">Change picture</span></div></div></div>'+
 lab("3 members")+
 '<div class="chat">'+tile(40,"#6c8ebf",False)+'<div class="t"><b>mira</b><span>Available</span></div></div>'+
 '<div class="chat">'+tile(40,"#d98cb3")+'<div class="t"><b>jonas · maker</b><span>Available</span></div><span style="color:#2f6fa6;font-size:12px">Make maker</span><span style="color:#a33;font-size:12px;margin-left:10px">Remove</span></div>'+
 '<div class="chat">'+tile(40,"#ffa94d")+'<div class="t"><b>You</b><span>Available</span></div></div>'+
 '<div class="chat" style="color:#2f93c4;font-weight:600">＋ Add people (your contacts)</div>'+
 sr("Med","Shared media, files, voice","24 items")+sr("Mute","Mute this chat","Off · 1 hour · 8 hours · a week · until I turn it off",tag="server, all devices")+sr("Bell","Notify me","All · only when someone names me · nothing",tag="server, all devices")+sr("Inv","Invite someone by link","Creates a link that adds them to this group",tag="server")+sr("Lock","End-to-end encrypted","Keys set up on this phone")+sr("Arc","Archive this chat","For you only; keeps unread count")+
 '<div class="sr" style="color:#c0392b"><div class="ic" style="background:#fbe4e1;color:#c0392b">Out</div><b>Leave group</b></div>'+
 '<div class="n" style="padding:4px 16px;color:#6b7b88">Any member can rename and add their own contacts. Only the maker can remove people or hand the group to another member; if the maker leaves, the longest member takes over. Mute and notify level are kept on the server for each chat, so they are the same on every phone and on the desktop.</div>',style="height:1040px"))
# 7 new chat
P.append(phone("7 · New chat and new group",
 bar("New chat")+
 '<div style="padding:10px 14px;flex:none"><div class="in">Search your contacts</div></div>'+
 '<div class="chat">'+tile(40,"#6c8ebf")+'<div class="t"><b>mira</b><span>Available</span></div><span class="cb on"></span></div>'+
 '<div class="chat">'+tile(40,"#d98cb3")+'<div class="t"><b>jonas</b><span>Available</span></div><span class="cb on"></span></div>'+
 '<div class="chat">'+tile(40,"#9bc79a",True)+'<div class="t"><b>priya</b><span>Busy</span></div><span class="cb"></span></div>'+
 '<div class="card" style="margin:10px 14px"><b style="color:#355a88">Group details</b><div class="in">Group name</div><div class="in">Topic (optional)</div><div class="l"><span class="sw on" style="margin-left:0"></span><b>End-to-end encrypted</b></div><div class="n">Chosen at creation. The server then stores only ciphertext; keys are made on each phone.</div></div>'+
 '<div class="card" style="margin:0 14px"><b style="color:#355a88">Not a contact yet?</b><div class="l"><span class="btn p1">Find by username</span><span class="btn">Friend code</span></div></div>'+
 '<div style="margin-top:auto;padding:12px 14px 22px"><div class="btn p1" style="display:block;text-align:center;padding:10px">Create group</div></div>'))
# 8 search + emoji
P.append(phone("8 · Search, emoji and stickers",
 '<div class="bar"><span>‹</span><div style="flex:1;background:#fff;border-radius:16px;color:#6d6d6d;padding:6px 12px;font-size:13px">ridge</div></div>'+
 lab("Chats")+chat("Weekend plans","3 messages","","","#e0a96d")+
 lab("Messages")+
 '<div class="chat"><div class="t"><b>Weekend plans · jonas</b><span>I vote the <b style="background:#ffe27a">ridge</b> loop</span></div><span style="font-size:11px;color:#777">Sat</span></div>'+
 '<div class="chat"><div class="t"><b>mira</b><span>Ridge loop, I think.</span></div><span style="font-size:11px;color:#777">Sat</span></div>'+
 '<div class="n" style="padding:4px 16px;color:#6b7b88">Encrypted chats are searched on this phone only.</div>'+
 '<div class="sheet" style="height:270px;background:#f4f9fc;border-top:1px solid #cfe3ef"><div class="l" style="gap:18px;font-weight:600;color:#355a88"><span style="border-bottom:2px solid #2f93c4">Emoji</span><span>Stickers</span><span>GIFs</span></div><div class="in">Search emoji</div>'+
 '<div style="display:grid;grid-template-columns:repeat(8,1fr);gap:8px">'+''.join(f'<span style="aspect-ratio:1;background:{c};border-radius:50%"></span>' for c in ["#ffe97a","#ffd05a","#f9a0a0","#ffe97a","#a9d2f2","#ffe97a","#bfe0c8","#f4b6d6"]*2)+'</div><div class="n">Stickers from your pictures, Signal packs, Noto, nekos.best and Wikimedia. Searches go from the phone to the service.</div></div>'))
body = f'''<div style="width:1760px;box-sizing:border-box;background:#e9eef2;padding:40px;display:flex;flex-direction:column;gap:24px;font-family:'Segoe UI',system-ui,sans-serif">
<div><h1 style="margin:0;font-size:32px;color:#1b3c5a">Ember mobile v2 · Hearth skin on the real app structure (1 of 3)</h1><div class="n" style="max-width:1150px;margin-top:6px">Redrawn against Ember 1.15 and the Hearth 1.2 API. Ember has three tabs (Chats, Contacts, Settings), a New chat button, a connection banner, encrypted chats, archive, forwarding, multi-select and an attach sheet; those are kept exactly. The Hearth skin only changes how they look: sky header, framed tiles, presence squares in Contacts, glossy bubbles, and the "name says:" cue.</div></div>
<div style="display:grid;grid-template-columns:repeat(4,390px);gap:30px 40px">{''.join(P)}</div></div>'''
open('../cv/project/MobileA.dc.html','w',encoding='utf-8').write(page("Mobile v2: chats, contacts, conversation",1760,1960,body))
