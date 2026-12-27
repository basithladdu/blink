"""Fails when a 64-bit Windows exe holds 32-bit load-time fix-ups. GNU ld adds them to
thread-local offsets, and the app then crashes at start.   python tools/check-exe.py Blink.exe"""
import collections, struct, sys
b = open(sys.argv[1], 'rb').read()
u16 = lambda o: struct.unpack_from('<H', b, o)[0]
u32 = lambda o: struct.unpack_from('<I', b, o)[0]
pe = u32(0x3c)
opt = pe + 24
rva, size = u32(opt + 112 + 5 * 8), u32(opt + 112 + 5 * 8 + 4)
sections = [struct.unpack_from('<8sIIII', b, opt + u16(pe + 20) + 40 * i) for i in range(u16(pe + 6))]
at = next(rva - va + raw for _, _, va, length, raw in sections if va <= rva < va + length)
kinds, end = collections.Counter(), at + size
while at < end and u32(at + 4):
    for o in range(at + 8, at + u32(at + 4), 2):
        kinds[u16(o) >> 12] += 1
    at += u32(at + 4)
print(f'linker {b[opt + 2]}.{b[opt + 3]}, fix-ups by kind {dict(kinds)}')
sys.exit(1 if kinds[3] else 0)
