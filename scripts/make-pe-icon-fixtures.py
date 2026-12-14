#!/usr/bin/env python3
"""Synthetic resource-only PE files, containing no runnable code or third-party artwork."""
import pathlib, struct, zlib
out=pathlib.Path(__file__).resolve().parent.parent/'tests/fixtures'
def chunk(t,d):return struct.pack('<I',len(d))[::-1]+t+d+struct.pack('>I',zlib.crc32(t+d))
def png(n):
 raw=b''.join(b'\0'+bytes([0,255,0,255])*n for _ in range(n))
 return b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',n,n,8,6,0,0,0))+chunk(b'IDAT',zlib.compress(raw))+chunk(b'IEND',b'')
def dib(n):
 # 32bpp BGRA red with opaque alpha; AND mask rows padded to DWORDs.
 return struct.pack('<IiiHHIIiiII',40,n,n*2,1,32,0,n*n*4,0,0,0,0)+bytes([0,0,255,255])*n*n+b'\0'*(((n+31)//32)*4*n)
def build(bits, payloads):
 r=bytearray(16)
 def table(items):
  off=len(r);r.extend(bytes(16+8*len(items)));struct.pack_into('<H',r,off+14,len(items))
  for i,(key,target) in enumerate(items):struct.pack_into('<II',r,off+16+8*i,key,target)
  return off
 # Allocate tables bottom-up with fixed explicit type/name/language hierarchy.
 refs=[]
 for i,(n,payload) in enumerate(payloads,1):
  data=len(r);r.extend(bytes(16));lang=table([(1033,data)]);refs.append((i,0x80000000|lang,data,n,payload))
 icon_type=table([(i,target) for i,target,*_ in refs])
 groupdata=len(r);r.extend(bytes(16));grouplang=table([(1033,groupdata)]);grouptype=table([(1,0x80000000|grouplang)])
 # Root must start at offset zero; reserve entries by relocating all tables 16 bytes.
 r=bytearray(16)+r
 # Instead of patching offsets recursively, leave root at zero with its entries in
 # the inserted gap; shift all recorded table/data offsets and their targets.
 # Original root header is now at16, overwritten by the two root entries.
 struct.pack_into('<H',r,14,2)
 struct.pack_into('<IIII',r,16,3,0x80000000|(icon_type+16),14,0x80000000|(grouptype+16))
 for _,target,data,_,_ in refs:
  lang=(target&0x7fffffff)+16
  struct.pack_into('<I',r,lang+20,data+16)
 for off in [icon_type,grouptype]:
  off+=16;count=struct.unpack_from('<H',r,off+14)[0]
  for i in range(count):
   at=off+20+8*i;v=struct.unpack_from('<I',r,at)[0];struct.pack_into('<I',r,at,(v&0x80000000)|((v&0x7fffffff)+16))
 struct.pack_into('<I',r,grouplang+16+20,groupdata+16)
 group=struct.pack('<HHH',0,1,len(refs))
 for i,_,data,n,payload in refs:
  offset=len(r);r.extend(payload);struct.pack_into('<IIII',r,data+16,0x1000+offset,len(payload),0,0)
  group+=struct.pack('<BBBBHHIH',n%256,n%256,0,0,1,32,len(payload),i)
 offset=len(r);r.extend(group);struct.pack_into('<IIII',r,groupdata+16,0x1000+offset,len(group),0,0)
 optsize=240 if bits==64 else 224
 headers=bytearray(512);headers[:2]=b'MZ';struct.pack_into('<I',headers,60,128);headers[128:132]=b'PE\0\0'
 struct.pack_into('<HHIIIHH',headers,132,0x8664 if bits==64 else 0x14c,1,0,0,0,optsize,2)
 opt=152;struct.pack_into('<H',headers,opt,0x20b if bits==64 else 0x10b)
 struct.pack_into('<II',headers,opt+32,4096,512)
 struct.pack_into('<II',headers,opt+56,8192,512)
 dirs=112 if bits==64 else 96;struct.pack_into('<I',headers,opt+dirs-4,16);struct.pack_into('<II',headers,opt+dirs+16,0x1000,len(r))
 sec=opt+optsize;headers[sec:sec+8]=b'.rsrc\0\0\0';struct.pack_into('<IIII',headers,sec+8,len(r),0x1000,len(r),512)
 return headers+r
for name,bits,payloads in [('icon-png-pe64.exe',64,[(16,dib(16)),(64,png(64))]),('icon-dib-pe32.exe',32,[(32,dib(32))])]:
 (out/name).write_bytes(build(bits,payloads))
