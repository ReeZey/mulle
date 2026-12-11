# list chunks of a little-endian XFIR (RIFX) director file via mmap; optional base offset
import sys,struct
path=sys.argv[1]; base=int(sys.argv[2],0) if len(sys.argv)>2 else 0
d=open(path,'rb').read()
assert d[base:base+4]==b'XFIR', d[base:base+4]
size=struct.unpack('<I',d[base+4:base+8])[0]
print('codec',d[base+8:base+12][::-1],'size',size)
# imap at base+12
p=base+12
tag=d[p:p+4][::-1]; ln=struct.unpack('<I',d[p+4:p+8])[0]
cnt,mmapoff=struct.unpack('<II',d[p+8:p+16])
print('imap',tag,'mmapoff',hex(mmapoff))
m=mmapoff
print('mmap tag',d[m:m+4][::-1])
hdr=struct.unpack('<HHiiiii',d[m+8:m+8+24])
hl,el,cmax,cused,junk,j2,free=hdr
out=[]
for i in range(cused):
    e=m+8+hl+i*el
    t=d[e:e+4][::-1].decode('latin1'); l,o=struct.unpack('<Ii',d[e+4:e+12])
    out.append((i,t,l,o))
for x in out:
    if x[1] not in ('free','junk'): print(*x)
