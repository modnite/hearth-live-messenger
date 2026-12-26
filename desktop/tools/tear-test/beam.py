"""A screen on X11 without a compositor: reads the server's picture line by line, as a 60 Hz screen would, and counts torn ones.

    Xvfb :50 -screen 0 1920x1080x24 -fbdir /tmp/fb & DISPLAY=:50 openbox &
    DISPLAY=:50 target/release/tear-test 8 &  sleep 2; python3 beam.py /tmp/fb/Xvfb_screen0

Dec 26 2026, 181 screens each: 155-159 torn with plain softbuffer, 0-2 with desktop/patches/softbuffer.
"""
import mmap,struct,sys,time
f=open(sys.argv[1],'rb'); m=mmap.mmap(f.fileno(),0,prot=mmap.PROT_READ)
h=struct.unpack('>25I',m[:100]); off=h[0]+h[19]*12; H=h[5]; stride=h[12]
P=1000000//60/1e6; BLANK=0.0015; end=time.monotonic()+6; torn=n=0; seen=set()
while time.monotonic()<end:
    t=time.monotonic(); start=(int(t/P)+1)*P+BLANK; line=0; greys=[]
    while line<H:
        b=min(H,int((time.monotonic()-start)/(P-BLANK)*H)+1)
        if b<=line: continue
        for y in range(max(line,b-40) if b-line>200 else line,b,4): greys.append(m[off+y*stride+1200])
        line=b
    g={x for x in greys if x}; n+=1; torn+=len(g)>1; seen|=g
print(f"{n} screens, TORN {torn}, greys {len(seen)}")
