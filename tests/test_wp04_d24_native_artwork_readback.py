"""Future D24 E04 half: real signed outputs and separate format readback.

Two completed authorized E04 revisions (APNG and Ugoira) must originate from
the same accepted flat plate, exact Motion sources and requested conditions.
The fixture never substitutes an image, a precomputed trajectory or an
owner success flag for the actual native source state.
"""
from __future__ import annotations

import json
import math
import os
import struct
import tempfile
import zipfile
import zlib
from fractions import Fraction
from hashlib import sha256
from pathlib import Path

from asterion.native_host import NativeLibrary
from asterion.owned.contracts import OwnedFault
from test_wp04_planar_correction_qualification import _value


SIZE=(1600,2400)
PLAYBACK_COUNT=120
FRAME_DURATION=Fraction(1,20)


def pinned_bytes_to_file(session, pin, path, maximum):
    revision=pin["revision"]
    identity=pin["resource"]
    descriptor=session.request({"method":"nativeQuery","operation":"resourceInfo","id":identity,"revision":revision})
    assert descriptor["revision"]==revision and descriptor["namespace"]==pin["namespace"]
    info=descriptor["info"];extent=info["size"]
    assert isinstance(maximum,int) and 0<extent<=maximum and info["sha256"]==pin["sha256"]
    digest=sha256()
    with path.open("xb") as output:
        for first in range(0,extent,1<<16):
            end=min(first+(1<<16),extent)
            result=session.request({"method":"nativeResourceRead","id":identity,"revision":revision,"start":first,"end":end})
            assert (result["namespace"],result["revision"],result["resource"],result["start"],result["end"],result["sha256"])==(
                pin["namespace"],revision,identity,first,end,pin["sha256"])
            value=result["bytes"]
            raw=bytes(value["nativeBytes"] if isinstance(value,dict) else value)
            assert len(raw)==end-first
            digest.update(raw);output.write(raw)
    assert digest.hexdigest()==pin["sha256"]


def independent_apng_clock(file):
    """Read the actual Portable Network Graphics chunk stream incrementally."""
    durations=[];seen_control=None;sequence=0;dimensions=None
    with file.open("rb") as stream:
        assert stream.read(8)==b"\x89PNG\r\n\x1a\n"
        ended=False
        while not ended:
            size_kind=stream.read(8)
            assert len(size_kind)==8
            size,kind=struct.unpack(">I4s",size_kind)
            checksum=zlib.crc32(kind);remaining=size;small=b""
            while remaining:
                block=stream.read(min(remaining,1<<16))
                assert block
                if kind in (b"IHDR",b"fcTL",b"fdAT",b"acTL") and not small:
                    small=block[:26]
                checksum=zlib.crc32(block,checksum);remaining-=len(block)
            actual=stream.read(4)
            assert len(actual)==4 and struct.unpack(">I",actual)[0]==checksum&0xffffffff
            if kind==b"IHDR":
                assert size==13 and dimensions is None
                dimensions=struct.unpack(">II",small[:8])
            elif kind==b"acTL":
                assert size==8 and seen_control is None
                seen_control=struct.unpack(">II",small)
            elif kind==b"fcTL":
                assert size==26 and seen_control is not None
                assert struct.unpack(">I",small[:4])[0]==sequence
                n,d=struct.unpack(">HH",small[20:24])
                durations.append(Fraction(n,d or 100));sequence+=1
            elif kind==b"fdAT":
                assert size>4 and struct.unpack(">I",small[:4])[0]==sequence
                sequence+=1
            elif kind==b"IEND":
                assert size==0 and not stream.read(1)
                ended=True
    assert dimensions==SIZE and seen_control==(PLAYBACK_COUNT,0)
    assert durations==[FRAME_DURATION]*PLAYBACK_COUNT


def qtime(value):
    return Fraction(value["numerator"],value["denominator"])


def compare_vec(actual,expected,atol):
    assert len(actual)==len(expected)
    assert all(math.isclose(x,y,rel_tol=0.,abs_tol=atol) for x,y in zip(actual,expected,strict=True))


def observe_motion(motion, observer, case):
    assert observer["complete"] and observer["coherent"]
    before=motion["sampled"];actual=motion["solved"]
    assert motion["artwork"]["frame"]=="original-pixels" and not motion["artwork"].get("dynamics")
    assert before["duplicatePlaybackEndpoint"] is False and before["frameCount"]==PLAYBACK_COUNT
    knots=list(map(qtime,before["times"]))
    assert knots==[i*FRAME_DURATION for i in range(PLAYBACK_COUNT+1)]
    assert len(actual["frames"])==len(knots) and actual["converged"]
    calls=before["calls"]
    assert len(calls)==2 and calls[0]["pin"]!=calls[1]["pin"]
    assert len(case["motionOwners"])==2
    assert {r["role"] for r in case["motionOwners"]}=={"hair","ribbon"}
    for expected in case["motionOwners"]:
        matches=[call for call in calls if all(call["pin"][k]==expected[k] for k in ("namespace","revision"))]
        assert len(matches)==1
        assert matches[0]["invocation"]["result"]["source"]==matches[0]["pin"]
        assert len(matches[0]["choices"])==1
        assert Fraction(*matches[0]["choices"][0]["choice"]["period"])==(2 if expected["role"]=="hair" else 3)
    assert len(case["requiredIndependentAnchors"])>=2
    for landmark in case["requiredIndependentAnchors"]:
        # Independent fixture anchors are mapped against the actual native
        # region, not guessed from a point number in the generated package.
        (region,)=tuple(r for r in motion["artwork"]["regions"] if r["id"]==landmark["region"])
        point=region["pointOffset"]+landmark["nativePointOrdinal"]
        before_point=region["points"][landmark["nativePointOrdinal"]]["position"]
        for frame in actual["frames"]:
            compare_vec(frame["points"][point],before_point,case["anchorTolerancePixels"])
    beginning,end=actual["frames"][0],actual["frames"][-1]
    for a,z in zip(beginning["points"],end["points"],strict=True):
        compare_vec(a,z,case["seamTolerancePixels"])
    for a,z in zip(beginning["velocity"],end["velocity"],strict=True):
        assert math.isclose(a,z,rel_tol=0.,abs_tol=case["seamTolerancePixelsPerSecond"])
    # D24's enrolled design fixes those explanatory reference controls.
    # The output must contain actual corresponding moved tip positions.
    for tip,current_frame,displacement in ((case["hairTip"],10,6.),(case["ribbonTip"],15,4.)):
        (region,)=tuple(r for r in motion["artwork"]["regions"] if r["id"]==tip["region"])
        at=region["pointOffset"]+tip["nativePointOrdinal"]
        axis=tip["xAxis"]
        assert axis in (0,1)
        start=beginning["points"][at][axis];quarter=actual["frames"][current_frame]["points"][at][axis]
        assert math.isclose(quarter-start,displacement,rel_tol=0.,abs_tol=case["analyticTipTolerancePixels"])


def qualified_source(library, constructed, target, maximum, input_sha, case):
    with library.open(constructed["package"],**constructed["openOptions"]) as session:
        pinned_bytes_to_file(session,constructed,target,maximum)
        source=_value(session,constructed,"/payload/animationSourceState")
        assert source["schema"]=="asterion.native-planar-animation-source/1" and source["motionBound"]
        assert source["sourceSha256"]==input_sha and source["frameCount"]==PLAYBACK_COUNT
        assert tuple(reversed(source["extent"]))==SIZE and qtime(source["delay"])==FRAME_DURATION
        motion=_value(session,constructed,"/payload/motionConstruction")
        observer=_value(session,constructed,"/payload/motionVerification")
        observe_motion(motion,observer,case)
        provenance=[row for window in source["nativeWindows"] for row in window["artworkFrameProvenance"]]
        assert [item["frame"] for item in provenance]==list(range(PLAYBACK_COUNT))
        assert all(row["schema"]=="asterion.native-artwork-frame-provenance/1" and not row["completionIsCanonicalObservation"]
                   and row["protectedConflicts"]==0 for row in provenance)
        return provenance


def test_d24_preserves_original_pixels_and_exact_clock_in_actual_apng_and_ugoira():
    from PIL import Image,ImageChops,ImageOps
    filename=os.environ.get("ASTERION_WP04_D24_READBACK_CASE")
    if not filename:
        raise OwnedFault("unacquired_acceptance_case","Freeze the actual D24 original plate/mask and both signed E04 outputs")
    case=json.loads(Path(filename).read_text("utf-8"))
    if case.get("schema")!="asterion.e04-d24-native-artwork-readback/1" or case.get("executionAuthorized") is not True:
        raise OwnedFault("permission_denied","D24 needs independently authorized execution and original inputs")
    library=NativeLibrary(case["nativeLibrary"])
    with tempfile.TemporaryDirectory() as parent:
        root=Path(parent);plate=root/"original.png";mask_file=root/"authority.png";apng=root/"playback.apng";ugo=root/"playback.zip"
        for path,resource in ((plate,case["original"]), (mask_file,case["editableMask"])):
            with library.open(resource["package"],**resource["openOptions"]) as session:
                pinned_bytes_to_file(session,resource,path,case["maximumSourceBytes"])
        expected=qualified_source(library,case["apng"],apng,case["maximumEncodedBytes"],case["original"]["sha256"],case)
        assert expected==qualified_source(library,case["ugoira"],ugo,case["maximumEncodedBytes"],case["original"]["sha256"],case)
        independent_apng_clock(apng)
        with Image.open(plate) as raw,Image.open(mask_file) as mask:
            assert raw.size==mask.size==SIZE and mask.mode=="L"
            assert mask.histogram()[0]+mask.histogram()[255]==SIZE[0]*SIZE[1]
            original=raw.convert("RGBA")
            authorized=mask.copy()
        protect=ImageOps.invert(authorized)
        assert protect.getpixel((400,600))==255 and original.getpixel((400,600))==(28,44,72,255)
        names=[f"{i:08}.png" for i in range(PLAYBACK_COUNT)];proved_change=False
        with zipfile.ZipFile(ugo) as archive,Image.open(apng) as animated:
            assert animated.size==SIZE and animated.n_frames==PLAYBACK_COUNT
            assert archive.namelist()==[*names,"animation.json"]
            timing=archive.getinfo("animation.json")
            assert 0<timing.file_size<=32768
            manifest=json.loads(archive.read(timing))
            assert manifest=={"frames":[{"file":name,"delay":50} for name in names]}
            for i,name in enumerate(names):
                info=archive.getinfo(name)
                assert 0<info.file_size<=case["maximumEncodedFrameBytes"]
                animated.seek(i)
                frame=animated.convert("RGBA")
                with archive.open(info) as entry,Image.open(entry) as image:
                    assert image.size==SIZE and image.n_frames==1
                    counterpart=image.convert("RGBA")
                assert all(layer.getbbox() is None for layer in ImageChops.difference(frame,counterpart).split())
                difference=ImageChops.difference(frame,original)
                assert all(ImageChops.multiply(layer,protect).getbbox() is None for layer in difference.split())
                row=expected[i]
                if row["newlyUncoveredPixels"]>0:
                    index=row["firstNewlyUncovered"]
                    x,y=index%SIZE[0],index//SIZE[0]
                    assert 0<=y<SIZE[1] and authorized.getpixel((x,y))==255
                    proved_change|=frame.getpixel((x,y))!=original.getpixel((x,y))
                else:
                    assert row["firstNewlyUncovered"] is None
        assert proved_change
