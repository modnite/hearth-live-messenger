from lib import *
P=[]
P.append(phone("1 · Settings tab",
 '<div class="sky" style="padding:16px;flex:none"><div class="l">'+tile(60,"#ffa94d")+'<div><div style="font-size:20px">b</div><div style="font-size:12.5px">@b · Available ▾</div></div><span class="btn" style="margin-left:auto">Edit profile</span></div></div>'+
 lab("Preferences")+sr("Bell","Notifications and sounds","Alerts, message sound, ringtone")+sr("Pal","Appearance","Skin, theme, accent colour, chat wallpaper")+sr("Kbd","Chats and calls","Typing, photos, nudges, camera, echo")+sr("GIF","GIFs and stickers","Where to search, optional keys")+
 lab("Account and security")+sr("Usr","Username and password","Change either one")+sr("2FA","Two-step sign-in","A code from an authenticator app",tag="server feature")+sr("Bak","Backup and encryption","Automatic backups, restore, your key",tag="server feature")+
 lab("About")+sr("i","About Ember","Version 1.15.0, the server, updates, source code")+sr("Bug","Send crash reports","To your Hearth server, so a fix can be made",sw=True)+
 '<div class="sr" style="color:#c0392b"><div class="ic" style="background:#fbe4e1;color:#c0392b">Out</div><b>Sign out</b></div>'+nav(2)))
P.append(phone("2 · Appearance and skins",
 bar("Appearance")+
 '<div style="padding:12px 14px;display:grid;grid-template-columns:1fr 1fr;gap:10px;flex:none">'+
 '<div class="card" style="border:2px solid #2f93c4"><div style="height:70px;border-radius:8px;background:linear-gradient(#49a9d6,#eaf5fb)"></div><b>Hearth</b><span class="n">Sky, glossy bubbles, tiles</span></div>'+
 '<div class="card"><div style="height:70px;border-radius:8px;background:linear-gradient(#fff,#ffdbcb)"></div><b>Ember</b><span class="n">Flat bubbles, round pictures</span></div></div>'+
 sr("Skin","Skin","Hearth · import or export a skin",tag="new")+
 sr("Aa","Theme","Same as the phone · Light · Dark · Black (OLED)")+sr("Col","Accent colour","Sky blue (Hearth default)")+sr("Mat","Use phone colours","Take colours from Android instead",sw=False)+
 sr("Say","“Name says:” lines","Who is speaking above a run of messages",sw=True,tag="skin")+sr("Tile","Framed picture tiles","Square pictures, green ring when online",sw=True,tag="skin")+
 sr("Den","Density","Comfortable · Compact (20 dp rows)",tag="skin")+
 sr("Wall","Chat wallpaper","Sky wash · doodles on · dim 0%")+
 '<div class="sr"><div class="ic">Rst</div><div><b>Follow the skin again</b><span class="s">Forget the choices above that you changed</span></div></div>'+
 '<div class="n" style="padding:6px 16px;color:#6b7b88">Your choices always win over the skin. Switching skin never changes your accent, theme or wallpaper unless you ask.</div>'))
P.append(phone("3 · Notifications and sounds",
 bar("Notifications and sounds")+lab("Message and call alerts")+
 sr("On","Message and call alerts","Stay connected so they arrive on time",sw=True)+sr("Inst","Instant delivery","Stays connected; one small silent notification",sw=True)+
 sr("Txt","Show message text","Off shows only “New message” on the lock screen",sw=True)+sr("Bat","Let Ember run without being put to sleep","Opens Android battery settings")+
 sr("Lo","Low battery in calls","Warns you and the others at 20, 15, 10 and 5 percent",sw=True)+
 lab("Sounds")+sr("Snd","In-chat sounds","Message arriving, sent, someone typing",sw=True,tag="this device")+sr("Msg","Message sound","Phone default")+sr("Ring","Call ringtone","Phone default")+sr("Nud","Nudge sound","Classic nudge")+
 sr("Try","Try a message alert","Shows one now with your sound")+'<div class="sr"><div class="ic">Rst</div><div><b>Use Ember\'s own sounds</b><span class="s">Back to the default chime and ringtone</span></div></div>'))
P.append(phone("4 · Chats and calls",
 bar("Chats and calls")+
 sr("Ent","Enter sends","Off: Enter adds a new line",sw=False)+sr("Say","Read messages aloud","In the open chat, one at a time",sw=False)+
 sr("Abc","Check spelling","Underline misspelt words (Android spell checker)",sw=True)+sr("Tst","Test spell checking","See what your spell checker finds")+
 lab("Photos and nudges")+sr("HD","Send photos and videos in HD","Off sends a smaller copy that arrives faster",sw=False)+sr("Nud","Nudge button","In the top bar. Off puts it in the paperclip menu",sw=True)+
 lab("Calls")+sr("Mir","Mirror my own picture","You see yourself like a mirror; others see you as you are",sw=True)+sr("Flp","Flip front camera for others","On if people see you mirrored",sw=True,tag="Samsung")+sr("Eco","Extra echo cancelling","If the other person hears themselves back",sw=False)+
 lab("End-to-end encryption")+sr("Key","This phone can read encrypted chats","Key 7 · tap to check again")))
P.append(phone("5 · Backup and encryption",
 bar("Backup and encryption")+
 '<div class="card" style="margin:12px 14px 0;background:#e6f2f9"><div class="l"><b style="color:#355a88">Hearth server</b><span class="tg s">quota 4096 MB · file max 1024 MB</span></div><div style="height:8px;border-radius:4px;background:#cfe3ef"><div style="width:22%;height:8px;border-radius:4px;background:#2f93c4"></div></div><div class="n">903 MB used. Shown only when the server says backups are on.</div></div>'+
 lab("Places")+sr("Srv","This server","Sealed files stored for your account")+sr("Dir","Folder or cloud drive","Drive, OneDrive, Proton, Dropbox through their apps")+sr("Dav","WebDAV or Nextcloud","Checked before it is added")+
 sr("S3","S3-compatible storage","Bucket, key, secret")+sr("FTP","FTP or FTPS","Host, user, password")+sr("SSH","SFTP","Host, user, key")+
 lab("Schedule and contents")+sr("Clk","Schedule","Daily at 03:00 · only on Wi-Fi",sw=True)+sr("Hst","Chat history","A readable copy of your conversations",sw=True)+sr("Mdi","Pictures, videos and files","Files over 64 MB are left out",sw=True)+sr("Kp","Keep the last 3","Older ones are removed")+
 sr("Key","Backup key","AES-256-GCM. Show it to read a backup on a computer")+sr("Rst","Restore","From a place or a file · offered on first sign-in")))
P.append(phone("6 · Two-step sign-in",
 bar("Two-step sign-in")+
 '<div style="padding:18px 16px;display:flex;flex-direction:column;gap:12px"><div class="card"><b style="color:#355a88">1 · Add to your authenticator app</b><div style="height:130px;width:130px;background:repeating-linear-gradient(90deg,#222 0 6px,#fff 6px 12px);align-self:center;border:6px solid #fff;outline:1px solid #cfe3ef"></div><div class="in">JBSWY3DP… (copy)</div></div><div class="card"><b style="color:#355a88">2 · Enter the 6-digit code</b><div class="in">123 456</div><div class="btn p1" style="align-self:flex-start">Turn on</div></div>'+
 '<div class="card"><b style="color:#355a88">Recovery codes</b><div style="font-family:Consolas,monospace;font-size:13px;line-height:1.6">K7Q4-MX2A · 9RTV-31HB<br>LP0Z-88QW · C5DD-ENF2</div><div class="l"><span class="btn">Copy</span><span class="btn">Save as file</span></div><div class="n">Each code works once. At sign-in the server asks for the code when it replies needs2fa.</div></div>'+
 '<div class="btn dg" style="align-self:flex-start">Turn off two-step</div></div>'))
P.append(phone("7 · Pre-call screen",
 '<div style="flex:1;background:linear-gradient(#27303f,#10202b);display:flex;flex-direction:column;color:#e8f1f7"><div style="padding:16px;display:flex;gap:10px"><span>‹</span><b>Weekend plans</b></div>'+
 '<div style="margin:6px 20px;height:330px;border-radius:20px;background:#1a2736;border:2px solid #2f93c4;display:flex;align-items:flex-end;padding:12px;font-size:12px">Camera preview · rear lens</div>'+
 '<div class="l" style="justify-content:center;padding:12px;gap:8px"><span class="btn">Front</span><span class="btn p1">Main</span><span class="btn">Wide</span></div>'+
 '<div class="card" style="margin:0 20px;background:#1a2736;border-color:#2a3a48"><div class="l">Microphone <div style="flex:1;height:8px;border-radius:4px;background:#2a3a48"><div style="width:55%;height:8px;border-radius:4px;background:#3fb53f"></div></div></div><div class="l">Audio output <b style="margin-left:auto">Speaker ▾</b></div></div>'+
 '<div class="l" style="justify-content:center;padding:18px;gap:22px;margin-top:auto"><span class="btn" style="padding:12px 26px">Voice only</span><span class="btn p1" style="padding:12px 30px">Join with video</span></div></div>'))
P.append(phone("8 · In-call",
 '<div style="flex:1;display:flex;flex-direction:column;background:#10202b;color:#e8f1f7"><div style="padding:14px 16px;display:flex;gap:10px;align-items:center"><span>‹</span><div><b>Weekend plans</b><div style="font-size:12px;opacity:.8">3 connected · 04:12</div></div><span style="margin-left:auto;font-size:11px;background:#2a3a48;border-radius:9px;padding:2px 8px">LiveKit · lock</span></div>'+
 '<div style="margin:0 12px;background:#fffbe6;color:#333;border-radius:10px;border:1px solid #e8d88a;padding:7px 12px;font-size:12.5px;display:flex">jonas\'s battery is at 15% <span style="margin-left:auto">✕</span></div>'+
 '<div style="flex:1;margin:10px 12px;display:grid;grid-template-columns:1fr 1fr;grid-template-rows:1.4fr 1fr;gap:8px"><div style="grid-column:1 / span 2;border-radius:16px;background:linear-gradient(135deg,#3b4a63,#27303f);border:3px solid #4cc04c;display:flex;align-items:flex-end;padding:10px">mira · speaking</div><div style="border-radius:16px;background:#243240;display:flex;align-items:flex-end;padding:10px">jonas · muted</div><div style="border-radius:16px;background:#243240;display:flex;align-items:flex-end;padding:10px">You · camera off</div></div>'+
 '<div class="l" style="justify-content:center;gap:8px;padding:4px 10px"><span class="btn">Fit</span><span class="btn">Share screen</span><span class="btn">Quality: Everyday</span></div>'+
 '<div style="display:flex;justify-content:space-around;padding:14px 10px 26px"><span class="cbtn">Mute</span><span class="cbtn">Camera</span><span class="cbtn">Audio</span><span class="cbtn">PiP</span><span class="cbtn" style="background:#c0392b">Leave</span></div></div>'))
body = f'''<div style="width:1760px;box-sizing:border-box;background:#e9eef2;padding:40px;display:flex;flex-direction:column;gap:24px;font-family:'Segoe UI',system-ui,sans-serif">
<div><h1 style="margin:0;font-size:32px;color:#1b3c5a">Ember mobile v2 · settings, security, backups and calls (2 of 3)</h1><div class="n" style="max-width:1150px;margin-top:6px">Every row name here is taken from Ember's real settings pages, in its real grouping. Rows gated by the server's feature flags (two-step, backups, calls) disappear when the server lacks them. Orange "this device" tags mark settings the server never sees. The new rows are the skin controls: they sit with Appearance, start from the skin, and can each be overridden.</div></div>
<div style="display:grid;grid-template-columns:repeat(4,390px);gap:30px 40px">{''.join(P)}</div></div>'''
open('../cv/project/MobileB.dc.html','w',encoding='utf-8').write(page("Mobile v2: settings, backups, calls",1760,1960,body))
