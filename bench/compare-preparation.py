"""Interleaved real folder-candidate and contained tile preparation trials."""
import csv
import json
import os
from pathlib import Path
import random
import struct
import subprocess
import sys
import tempfile
import zlib

before, after = map(lambda p: Path(p).resolve(), sys.argv[1:])
fixtures = Path(__file__).resolve().parents[1] / 'tests/fixtures'
randomizer = random.Random(317)
writer = csv.writer(sys.stdout)
writer.writerow(['trial','fixture','build','elapsed_us','prepare_us'])
with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    env = dict(os.environ, XDG_CACHE_HOME=str(root/'cache'))
    env.pop('JELLYFICHE_PRIVATE', None)
    folder = root/'large'
    folder.mkdir()
    for i in range(10000):
        path = folder/f'entry-{i:05}'
        path.touch()
        os.utime(path, (1700000000+i,1700000000+i))
    # Textured, partially transparent fixture in addition to the solid codec fixtures.
    w,h = 256,143
    def chunk(tag,data):
        return struct.pack('>I',len(data))+tag+data+struct.pack('>I',zlib.crc32(tag+data))
    pixels = b''.join(b'\0'+bytes(v for x in range(w) for v in
                       [(x+y)%256,y%256,(x*13+y*3)%256,200 if x%7==0 else 255]) for y in range(h))
    sample=root/'textured.png'
    sample.write_bytes(b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',w,h,8,6,0,0,0))+
                       chunk(b'IDAT',zlib.compress(pixels))+chunk(b'IEND',b''))
    inputs = [sample,fixtures/'red-avc.mp4',fixtures/'white.heic',folder]
    for p in inputs[:-1]:
        subprocess.run([before,'--measure-tile',p],env=env,check=True,stdout=subprocess.DEVNULL)
    for trial in range(24):
        randomizer.shuffle(inputs)
        for p in inputs:
            builds=[('before',before),('after',after)]
            randomizer.shuffle(builds)
            for label,exe in builds:
                if p==folder:
                    elapsed, names=subprocess.check_output([exe,'--measure-folder-preview',p],text=True).split(' ',1)
                    assert json.loads(names)==[f'entry-{i:05}' for i in range(9999,9993,-1)]
                    prep=''
                else:
                    elapsed,prep,width,height=subprocess.check_output([exe,'--measure-tile',p],text=True,env=env).split()
                    assert (width,height)==('256','208')
                writer.writerow([trial,p.name,label,elapsed,prep])
