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


def _corners(rect):
    x,y,w,h=rect
    return {(x,y),(x+w-1,y),(x,y+h-1),(x+w-1,y+h-1)}


def _inside(point,rect):
    return rect[0]<=point[0]<rect[0]+rect[2] and rect[1]<=point[1]<rect[1]+rect[3]


def _landmark_pairs(row,observed,target,budget,*,inverse=False):
    if min(*observed[2:],*target[2:])<2:
        _fail("Planar registration needs an actual two-dimensional observed patch")
    anchors=row.get("landmarks")
    if not isinstance(anchors,list) or not 4<=len(anchors)<=64:
        _fail("Lossless registration needs bounded independent fit and check landmarks")
    fit=[]; checks=[]; names=set(); seen=set(); seen_target=set()
    for anchor in anchors:
        budget.charge(work=24)
        if (not isinstance(anchor,dict) or set(anchor)!={"id","capture","target","partition"}
                or not isinstance(anchor["id"],str) or not 0<len(anchor["id"].encode("utf-8"))<=256
                or anchor["id"] in names or not _point(anchor["capture"]) or not _point(anchor["target"])
                or not _inside(anchor["capture"],observed) or not _inside(anchor["target"],target)
                or tuple(anchor["capture"]) in seen or tuple(anchor["target"]) in seen_target
                or anchor["partition"] not in ("fit","check")):
            _fail("Landmarks must identify distinct exact source and target lattice positions")
        at=tuple(anchor["capture"]); expected=tuple(anchor["target"])
        (fit if anchor["partition"]=="fit" else checks).append((expected,at) if inverse else (at,expected))
        names.add(anchor["id"]); seen.add(at); seen_target.add(expected)
    # No extrapolation beyond actual witnessed chart corners. The reserved
    # corner is independently checked and not used to fit any coefficient.
    corners=_corners(target if inverse else observed)
    if len(fit)<3 or not (corners&{a for a,_ in checks}) or corners-(seen_target if inverse else seen):
        _fail("Original patch lacks full corner coverage and an independent corner check")
    return fit,checks


def _anchors(row, observed, target, budget):
    fit,checks=_landmark_pairs(row,observed,target,budget)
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
    if {convert(p) for p in _corners(observed)}!=_corners(target) or any(convert(p)!=q for p,q in checks):
        _fail("Reserved direct landmarks contradict the fitted original tile or its exact extent")
    return convert


def _affine_capture_sampler(row,observed,target,budget):
    """Fit exact integer target→capture positions, never interpolated texels."""
    fit,checks=_landmark_pairs(row,observed,target,budget,inverse=True)
    (a,image_a),(b,image_b)=fit[:2]
    bx,by=b[0]-a[0],b[1]-a[1]
    third=next(((c,m) for c,m in fit[2:] if bx*(c[1]-a[1])!=by*(c[0]-a[0])),None)
    if third is None:
        _fail("Collinear observations cannot fit an affine chart registration")
    c,image_c=third
    cx,cy=c[0]-a[0],c[1]-a[1]
    determinant=bx*cy-by*cx
    matrix=[]; offset=[]
    for i in range(2):
        u,v=image_b[i]-image_a[i],image_c[i]-image_a[i]
        m0,n0=divmod(u*cy-v*by,determinant)
        m1,n1=divmod(bx*v-cx*u,determinant)
        shift=image_a[i]-m0*a[0]-m1*a[1]
        if n0 or n1 or any(not -(2**31)<=v<2**31 for v in (m0,m1,shift)):
            _fail("Affine evidence does not land on the exact measured capture lattice")
        matrix.append([m0,m1]);offset.append(shift)
    if matrix[0][0]*matrix[1][1]==matrix[0][1]*matrix[1][0]:
        _fail("Singular affine capture mapping cannot preserve distinct texels")
    sample=lambda p:tuple(m[0]*p[0]+m[1]*p[1]+delta for m,delta in zip(matrix,offset,strict=True))
    budget.charge(work=16*(len(fit)+len(checks)))
    if any(sample(p)!=q for p,q in fit) or any(sample(p)!=q for p,q in checks):
        _fail("Affine fit contradicts a measured original or reserved registration witness")
    if any(not _inside(sample(p),observed) for p in _corners(target)):
        _fail("At least one affine patch corner would extrapolate into unseen material")
    return sample,{"matrix":matrix,"offset":offset,"captureBounds":observed,"maximumResamplingError":0}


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
    affine=isinstance(witness,dict) and witness.get("schema")=="asterion.native-isolated-material-lattice-calibration/2"
    fields={"schema","derivative","partition","observationKind","captureOriginal",
        "artworkSha256","backingId","region","frontRegion","originalOccluder","captureRect","sourceRect",
        "landmarks","channels","sampling"}
    if affine:
        fields.add("maximumResamplingError")
    if (calibration.get("mime")!="application/asterion-native+json" or not isinstance(witness,dict)
            or set(witness)!=fields
            or witness["schema"] not in ("asterion.native-isolated-material-lattice-calibration/1",
                "asterion.native-isolated-material-lattice-calibration/2") or witness["derivative"]!="E04"
            or affine and (type(witness["maximumResamplingError"]) is not int or witness["maximumResamplingError"]!=0)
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
    if samples>maximum_samples or not affine and cw*ch!=sw*sh:
        _fail("Registered capture does not fit the complete measured sample budget")
    provenance=_pin(calibration)
    if affine:
        transform,lattice=_affine_capture_sampler(witness,witness["captureRect"],witness["sourceRect"],budget)
        provenance["sourceLattice"]=lattice
    else:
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
        x0,y0,w,h=(sx,sy,sw,sh) if affine else (cx,cy,cw,ch)
        for y in range(y0,y0+h):
            budget.charge(work=1)
            for x in range(x0,x0+w):
                first,second=transform((x,y))
                tx,ty=x,y
                px,py=first,second
                if not affine:
                    tx,ty=first,second
                    px,py=x,y
                index=(ty-sy)*sw+(tx-sx)
                original=pixels[py,px]
                if channels==3 and int(original[3])!=255:
                    _fail("An observed transparent source cannot be turned into opaque RGB paint")
                for c in range(channels):
                    values[c*plane+index]=int(original[c])/127.5-1.
        return {**{k:witness[k] for k in ("backingId","region","frontRegion","originalOccluder","artworkSha256",
                                        "sourceRect","channels","sampling")},"samples":values,
                "independentCalibration":{**cap,"partition":"protected-independent",
                                          "registrationCalibration":provenance}}
    except BaseException:
        if output:
            budget.release(output)
        raise
    finally:
        budget.release(retained)
