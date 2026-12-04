"""Reproduce the native profile examples from the preserved public v0.2 binaries."""
import struct, subprocess, shutil, tempfile
from pathlib import Path
from asterion.store import Package
from samples.build import obj, view

def build(dest):
    dest.mkdir(exist_ok=True,parents=True)
    old=Path(__file__).parent/"packages"
    with tempfile.TemporaryDirectory() as work:
        clip=Path(work)/"SignalMedia.asta"
        shutil.copyfile(old/clip.name,clip)
        with Package(clip,writable=True) as p:
            with open(Path(__file__).parent/"source/signal.webm","rb") as f: source=f.read()
            ivf=subprocess.check_output(["ffmpeg","-v","error","-i","pipe:0","-c:v","copy","-f","ivf","pipe:1"],input=source)
            pos=32;packets=[];offset=0
            while pos<len(ivf):
                n,_=struct.unpack_from("<IQ",ivf,pos);pos+=12
                packet=ivf[pos:pos+n];pos+=n;at=source.index(packet,offset);offset=at+n
                packets.append(dict(offset=at,size=n,key=not bool(packet[0]&1),ms=len(packets)*50))
            clip_rev=p.commit(expected=p.head(),objects=[obj("clip","media:clip",dict(durationMs=1000,
                video=dict(resource="oscillation",codec="vp8",packets=packets),audio=dict(resource="tone",codec="pcm16-wav")))])
            with Package(dest/"Phase.astk",create=True) as outer:
                outer.commit(expected=None,package_id="Phase",profile="knowledge",
                    objects=[view("phase","clip","Phase reference",source="SignalMedia/clip")],
                    embedded=[(p,clip_rev)],dependencies={"SignalMedia":clip_rev},metadata={"studio":{"home":"Phase/phase"}})
        shutil.copyfile(old/"Cranial.asterion",dest/"Cranial.asterion")
        with Package(dest/"Cranial.asterion",writable=True) as p:
            comp=p.object("grow");comp["value"]["compatibleBackends"]=["wasmi/0.46.0"]
            p.commit(expected=p.head(),objects=[comp],reason="qualified-portable-backend")

if __name__=="__main__":build(Path(__file__).parent/"native")
