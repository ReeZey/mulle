# Summarise a Director 4-6 RIFX/XFIR file (either endianness, uncompressed): chunk histogram,
# cast member types, linked external casts (MCsL), xtras (XTRl).
import sys,struct,collections,re
TYPES={1:'bitmap',2:'filmloop',3:'text',4:'palette',5:'picture',6:'sound',7:'button',8:'shape',9:'movie',10:'digitalvideo',11:'script',12:'richtext',13:'ole',14:'transition',15:'xtra'}
def info(path):
    d=open(path,'rb').read()
    le=d[:4]==b'XFIR'
    E='<' if le else '>'
    tag=lambda b:(b[::-1] if le else b).decode('latin1')
    mm=struct.unpack(E+'I',d[24:28])[0]
    hl,el,cmax,cused=struct.unpack(E+'HHii',d[mm+8:mm+20])
    chunks=[]
    for i in range(cused):
        e=mm+8+hl+i*el
        t=tag(d[e:e+4]); l,o=struct.unpack(E+'Ii',d[e+4:e+12])
        if t not in('free','junk'): chunks.append((t,l,o))
    hist=collections.Counter(t for t,_,_ in chunks)
    mtypes=collections.Counter()
    for t,l,o in chunks:
        if t=='CASt':
            mt=struct.unpack('>I',d[o+8:o+12])[0]  # CASt body is always big-endian
            mtypes[TYPES.get(mt,mt)]+=1
    def strs(t):
        out=[]
        for tt,l,o in chunks:
            if tt==t: out+= [s.decode('latin1') for s in re.findall(rb'[\x20-\x7e]{3,}',d[o+8:o+8+l])]
        return out
    return ('LE' if le else 'BE'),tag(d[8:12]),hist,mtypes,strs('MCsL'),strs('XTRl')
for p in sys.argv[1:]:
    end,codec,h,m,mcsl,xtrl=info(p)
    print(f"### {p.split('/')[-1]}  [{end} {codec}]")
    print('members:',dict(m))
    print('chunks:',' '.join(f'{k}:{v}' for k,v in sorted(h.items())))
    print('MCsL:',mcsl); print('XTRl:',xtrl); print()
