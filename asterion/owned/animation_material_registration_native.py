"""Lossless registration of grant-resolved isolated E04 layer originals.

Only exact observed planar raster lattice isometries are admitted. This does
not infer a camera view, synthesize unseen paint, or transfer an identity.
"""
from __future__ import annotations

from hashlib import sha256
import itertools
from pathlib import Path
import struct
from zlib import crc32

from .contracts import OwnedFault
from .resources import image_pixels


def _fail(message):
    raise OwnedFault("unacquired_registered_material",message)


def _point(value):
    return isinstance(value,list) and len(value)==2 and all(type(v) is int and 0<=v<2**31 for v in value)


def _digest(value):
    return isinstance(value,str) and len(value)==64 and all(c in "0123456789abcdef" for c in value)


def _pin(record):
    source=record.get("source")
    digest=record.get("sha256")
    revision=source.get("revision") if isinstance(source,dict) else None
    root=record.get("root")
    if (not isinstance(revision,str) or not 0<len(revision.encode("utf-8"))<=256 or revision=="self"
            or not isinstance(root,str) or not 0<len(root.encode("utf-8"))<=256 or root=="self" or not _digest(digest)):
        _fail("Raw observations and registration calibration need independent immutable provenance")
    return {"evidenceRoot":root,"revision":revision,"mediaSha256":digest}


def _anchors(row, observed, target, budget):
    x,y,w,h=observed
    if w<2 or h<2:
        _fail("Rotation needs an actual two-dimensional observed patch")
    tx,ty,tw,th=target
    inside=lambda p,rect:rect[0]<=p[0]<rect[0]+rect[2] and rect[1]<=p[1]<rect[1]+rect[3]
    anchors=row.get("landmarks")
    if not isinstance(anchors,list) or not 4<=len(anchors)<=64:
        _fail("Lossless registration needs bounded independent fit and check landmarks")
    fit=[]; checks=[]; names=set(); seen=set(); seen_target=set()
    for anchor in anchors:
        budget.charge(work=24)
        if (not isinstance(anchor,dict) or set(anchor)!={"id","capture","target","partition"}
                or not isinstance(anchor["id"],str) or not 0<len(anchor["id"].encode("utf-8"))<=256
                or anchor["id"] in names or not _point(anchor["capture"]) or not _point(anchor["target"])
                or not inside(anchor["capture"],observed) or not inside(anchor["target"],target)
                or tuple(anchor["capture"]) in seen or tuple(anchor["target"]) in seen_target
                or anchor["partition"] not in ("fit","check")):
            _fail("Landmarks must identify distinct exact source and target lattice positions")
        at=tuple(anchor["capture"]); expected=tuple(anchor["target"])
        (fit if anchor["partition"]=="fit" else checks).append((at,expected))
        names.add(anchor["id"]); seen.add(at); seen_target.add(expected)
    # The complete accepted rectangle is witnessed, not a crop extrapolated
    # outside the support of measured landmarks. At least one of its corners
    # has to be in the reserved check set and cannot fit any candidate.
    corners={(x,y),(x+w-1,y),(x,y+h-1),(x+w-1,y+h-1)}
    if len(fit)<3 or not (corners&{a for a,_ in checks}) or corners-seen:
        _fail("Original patch lacks full corner coverage and an independent corner check")
    a=fit[0][0]
    b=fit[1][0]
    if not any((b[0]-a[0])*(c[1]-a[1])!=(b[1]-a[1])*(c[0]-a[0]) for c,_ in fit[2:]):
        _fail("Collinear registration landmarks do not determine artwork orientation")
    found=[]
    # These are exact maps of integer decoded texels, not arbitrary 3D views,
    # fitted fractional color, or interpolation across outside support.
    for axes in ((0,1),(1,0)):
        for sign in itertools.product((-1,1),repeat=2):
            budget.charge(work=len(fit)*4)
            offset=tuple(fit[0][1][i]-sign[i]*a[axes[i]] for i in range(2))
            if all(tuple(offset[i]+sign[i]*p[axes[i]] for i in range(2))==q for p,q in fit):
                found.append((axes,sign,offset))
    if len(found)!=1:
        _fail("Original registration is inconsistent or geometrically ambiguous")
    axes,sign,offset=found[0]
    convert=lambda p:tuple(offset[i]+sign[i]*p[axes[i]] for i in range(2))
    t_corners={(tx,ty),(tx+tw-1,ty),(tx,ty+th-1),(tx+tw-1,ty+th-1)}
    if {convert(p) for p in corners}!=t_corners or any(convert(p)!=q for p,q in checks):
        _fail("Reserved direct landmarks contradict the fitted original tile or its exact extent")
    return convert


def _rect(value):
    return isinstance(value,list) and len(value)==4 and all(type(v) is int and 0<=v<2**31 for v in value) and min(value[2:])>0


def _read_capture(record,maximum_bytes,maximum_pixels,budget):
    size=record.get("bytes")
    if (record.get("mime")!="image/png" or not isinstance(record.get("path"),str)
            or type(size) is not int or not 33<=size<=maximum_bytes):
        _fail("Original registration requires a bounded grant-resolved still PNG")
    # Keep the byte and decoded allocations accounted until materialization.
    budget.charge(reserve=size*3+1)
    retained=size*3+1
    try:
        try:
            with Path(record["path"]).open("rb") as f:
                raw=f.read(size+1)
        except OSError as err:
            raise OwnedFault("unavailable_evidence","Authorized isolated original became unavailable") from err
        budget.charge(work=len(raw))
        if (len(raw)!=size or sha256(raw).hexdigest()!=record["sha256"]
                or raw[:16]!=b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR"):
            _fail("Authorized isolated source byte identity changed before registration")
        width,height,depth,kind=struct.unpack_from(">IIBB",raw,16)
        if depth!=8 or kind not in (2,6) or min(width,height)<=0 or width*height>maximum_pixels:
            _fail("Exact original registration requires bounded truecolor byte samples")
        # Strip no color profile or multiframe timing by assumption: the
        # certificate is explicitly for the shared native sRGB byte domain.
        # Inspect actual chunks before requesting the shared image decoder.
        start=8
        seen_end=False
        while start+12<=size:
            budget.charge(work=1)
            length,tag=struct.unpack_from(">I4s",raw,start)
            if start+12+length>size:
                _fail("Original PNG chunk length exceeds its byte identity")
            budget.charge(work=length)
            if crc32(memoryview(raw)[start+4:start+8+length])!=struct.unpack_from(">I",raw,start+8+length)[0]:
                _fail("Original PNG chunk differs from its stored CRC")
            if tag in (b"acTL",b"fcTL",b"fdAT",b"iCCP",b"cICP",b"eXIf",b"gAMA",b"cHRM",b"tRNS"):
                _fail("Color-transformed, animated or differently oriented evidence is not lossless sRGB registration")
            start+=12+length
            if tag==b"IEND":
                seen_end=length==0 and start==size
                break
        if not seen_end:
            _fail("Original isolated PNG lacks its exact still-image boundary")
        decoded_bytes=width*height*24
        budget.charge(work=width*height*12,reserve=decoded_bytes)
        retained+=decoded_bytes
        try:
            decoded=image_pixels(raw,maximum_pixels=maximum_pixels,maximum_frames=1)
        except (OSError,ValueError) as err:
            raise OwnedFault("invalid_evidence","Authorized original could not be decoded exactly") from err
        if (decoded["format"]!="PNG" or decoded["size"]!=[width,height] or decoded["orientation"]!=1
                or decoded["icc_profile"] is not None or decoded["mode"] not in ("RGB","RGBA")):
            _fail("Decoded original differs from the measured byte-lattice convention")
        return decoded["pixels"],retained
    except BaseException:
        budget.release(retained)
        raise


def enroll_lattice_backing(calibration, actual, authorized, *, maximum_bytes, maximum_pixels, maximum_samples, budget):
    native=calibration.get("native",{})
    witness=native.get("isolatedMaterialLatticeCalibration")
    if (calibration.get("mime")!="application/asterion-native+json" or not isinstance(witness,dict)
            or set(witness)!={"schema","derivative","partition","observationKind","captureOriginal",
                "artworkSha256","backingId","region","frontRegion","originalOccluder","captureRect","sourceRect",
                "landmarks","channels","sampling"}
            or witness["schema"]!="asterion.native-isolated-material-lattice-calibration/1" or witness["derivative"]!="E04"
            or witness["partition"]!="protected-independent" or witness["observationKind"]!="direct-isolated-srgb-layer-original"
            or not _digest(witness["artworkSha256"]) or not _rect(witness["captureRect"]) or not _rect(witness["sourceRect"])
            or witness["channels"] not in (3,4) or type(witness["channels"]) is not int):
        _fail("Raw original registration lacks its exact direct-isolated-layer calibration")
    cap=witness["captureOriginal"]
    key=cap.get("evidenceRoot") if isinstance(cap,dict) else None
    if not isinstance(key,str) or key not in authorized or key not in actual:
        _fail("Raw original is outside the current authorized E04 evidence roster")
    record=actual[key]
    if (not isinstance(record,dict) or record.get("root")!=key or _pin(record)!=cap
            or cap["mediaSha256"] in (calibration["sha256"],witness["artworkSha256"])):
        _fail("Raw capture, independent registration and animated artwork must be separate exact sources")
    sx,sy,sw,sh=witness["sourceRect"]
    cx,cy,cw,ch=witness["captureRect"]
    channels=witness["channels"]
    samples=sw*sh*channels
    if samples>maximum_samples or cw*ch!=sw*sh:
        _fail("Registered capture does not fit the complete measured sample budget")
    transform=_anchors(witness,witness["captureRect"],witness["sourceRect"],budget)
    pixels,retained=_read_capture(record,maximum_bytes,maximum_pixels,budget)
    output=0
    try:
        if cy+ch>pixels.shape[0] or cx+cw>pixels.shape[1]:
            _fail("A registered crop extends into unobserved capture pixels")
        budget.charge(reserve=samples*40,work=samples)
        output=samples*40
        values=[None]*samples
        plane=sw*sh
        for y in range(cy,cy+ch):
            budget.charge(work=1)
            for x in range(cx,cx+cw):
                tx,ty=transform((x,y))
                index=(ty-sy)*sw+(tx-sx)
                original=pixels[y,x]
                if channels==3 and int(original[3])!=255:
                    _fail("An observed transparent source cannot be turned into opaque RGB paint")
                for c in range(channels):
                    values[c*plane+index]=int(original[c])/127.5-1.
        return {**{k:witness[k] for k in ("backingId","region","frontRegion","originalOccluder","artworkSha256",
                                        "sourceRect","channels","sampling")},"samples":values,
                "independentCalibration":{**cap,"partition":"protected-independent",
                                          "registrationCalibration":_pin(calibration)}}
    except BaseException:
        if output:
            budget.release(output)
        raise
    finally:
        budget.release(retained)
