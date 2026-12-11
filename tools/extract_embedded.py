# extract an embedded little-endian XFIR movie from a projector, rebasing absolute offsets
import sys,struct
src,base,dst=sys.argv[1],int(sys.argv[2],0),sys.argv[3]
d=open(src,'rb').read()
size=struct.unpack('<I',d[base+4:base+8])[0]
m=bytearray(d[base:base+8+size])
mm=struct.unpack('<I',m[24:28])[0]-base
struct.pack_into("<I",m,24,mm)
hl,el,cmax,cused=struct.unpack('<HHii',m[mm+8:mm+20])
for i in range(cused):
    e=mm+8+hl+i*el
    t=bytes(m[e:e+4][::-1]); o=struct.unpack('<i',m[e+8:e+12])[0]
    if t not in (b'free',b'junk') and o>0: struct.pack_into('<i',m,e+8,o-base)
open(dst,'wb').write(m); print('wrote',dst,len(m))
