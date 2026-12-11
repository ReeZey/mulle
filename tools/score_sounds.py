#!/usr/bin/env python3
"""Print score sound-channel entries (castLib, member) per frame of a D6 movie.
Usage: python3 tools/score_sounds.py CD/MOVIES/10.DXR"""
import sys, struct
data = open(sys.argv[1], 'rb').read()
le = data[:4] == b'XFIR'
def tag(b): return b[::-1] if le else b
# find VWSC chunk by scanning (fourcc in file byte order)
want = tag(b'VWSC')
i = data.find(want)
while i != -1:
    ln = struct.unpack('<I' if le else '>I', data[i+4:i+8])[0]
    if data[i+12:i+16] == b"\xff\xff\xff\xfd": break
    i = data.find(want, i+1)
body = data[i+8:i+8+ln]
B = lambda o: struct.unpack('>i', body[o:o+4])[0]
total, u1, u2, cnt, cnt2, sizesum = [B(o) for o in range(0, 24, 4)]
offs = [B(24 + 4*k) for k in range(cnt+1)]
base = 24 + 4*(cnt+1)
e0 = body[base+offs[0]:base+offs[1]]
H = lambda o: struct.unpack('>i', e0[o:o+4])[0]
h = lambda o: struct.unpack('>h', e0[o:o+2])[0]
tl, hs, fc = H(0), H(4), H(8)
ver, rec, nch = h(12), h(14), h(16)
print('frames', fc, 'ver', ver, 'rec', rec, 'nch', nch)
buf = bytearray(rec * nch)
p = hs
f=0
while p < tl:
    f+=1
    fs = struct.unpack('>H', e0[p:p+2])[0]
    q = p + 2; end = p + fs
    while q < end:
        l, o = struct.unpack('>HH', e0[q:q+4]); q += 4
        buf[o:o+l] = e0[q:q+l]; q += l
    p = end
    # D6: channel index 3/4 = sounds, each rec bytes (castLib@0, member@2)
    for ch in (3, 4):
        cl, m = struct.unpack('>hh', buf[ch*rec:ch*rec+4])
        if m: print(f'frame {f} ch{ch} castLib={cl} member={m}')
