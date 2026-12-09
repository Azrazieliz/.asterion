"""Independent D24 original-video versus paired playable raster motion observation.

The protected evaluator fixture supplies small independent marker regions. Actual
centers are recovered with a bounded connected-component measurement, not the
producer's calibrated patch matcher, positions or claimed displacement.
"""
from base64 import b64decode
from binascii import Error
from fractions import Fraction
from hashlib import sha256

from .conformance import decode_video, rational, reserved
from .contracts import OwnedFault

SCHEMA="asterion.wp04-d24-independent-original-temporal-witness/1"
MEDIA={"video/quicktime","video/mp4","video/webm","video/x-ivf"}


def _fail(message):
    raise OwnedFault("incomplete_worked_fixture","D24 independently observed original motion: "+message)


def _sha(x):
    return isinstance(x,str) and len(x)==64 and all(c in "0123456789abcdef" for c in x)


def _label(x):
    return isinstance(x,str) and 0<len(x.encode("utf-8"))<=512


def _byte(x):
    return type(x) is int and 0<=x<=255


def _region(rect):
    return (isinstance(rect,list) and len(rect)==4 and all(type(v) is int for v in rect)
        and 0<=rect[0]<rect[2]<=1600 and 0<=rect[1]<rect[3]<=2400
        and 3<=rect[2]-rect[0]<=32 and 3<=rect[3]-rect[1]<=32)


def temporal_reference(truth):
    ref=(truth or {}).get("wp04OriginalTemporalAcceptance")
    if ref is None:
        return None
    required={"schema","id","capture","features"}
    if (not isinstance(ref,dict) or set(ref) not in (required,required|{"reappearingPaint"}) or ref["schema"]!=SCHEMA
            or not _label(ref["id"]) or ref["id"]=="none"):
        _fail("a distinct typed protected motion capture and bounded observed regions are required")
    capture=ref["capture"]
    if (not isinstance(capture,dict) or set(capture)!={"sha256","resource","mediaType","base64","maximumBytes"}
            or not _sha(capture["sha256"]) or not _label(capture["resource"]) or capture["mediaType"] not in MEDIA
            or type(capture["maximumBytes"]) is not int or not 33<=capture["maximumBytes"]<=16<<20
            or not isinstance(capture["base64"],str) or not 1<=len(capture["base64"])<=4*((capture["maximumBytes"]+2)//3)):
        _fail("the immutable unexported original video bytes and admission are required")
    rows=ref["features"]
    if not isinstance(rows,list) or not 2<=len(rows)<=16:
        _fail("bounded positive sample coverage of both ordinary Motion clips is required")
    seen=set()
    roles={}
    native_pairs=set()
    for row in rows:
        if (not isinstance(row,dict) or set(row)!={"role","nativeRole","fromFrame","toFrame","originalRegions","outputRegions",
                "marker","maximumChannelError","minimumAlpha","minimumPixels","maximumPixels","maximumDisplacementError"}
                or row["role"] not in ("hair","ribbon") or not _label(row["nativeRole"])
                or any(type(row[k]) is not int for k in ("fromFrame","toFrame","minimumPixels","maximumPixels","maximumDisplacementError"))
                or not 0<=row["fromFrame"]<row["toFrame"]<120 or not 1<=row["minimumPixels"]<=row["maximumPixels"]<=256
                or not 1<=row["maximumDisplacementError"]<=4 or not _byte(row["minimumAlpha"]) or row["minimumAlpha"]<128
                or not _byte(row["maximumChannelError"]) or row["maximumChannelError"]>12
                or not isinstance(row["marker"],list) or len(row["marker"])!=3 or not all(map(_byte,row["marker"]))):
            _fail("frozen marker bounds and exact endpoint frame indices are required")
        if any(not isinstance(row[k],list) or len(row[k])!=2 or not all(map(_region,row[k]))
               for k in ("originalRegions","outputRegions")):
            _fail("each actual observed endpoint needs a distinct bounded sampling neighborhood")
        key=(row["role"],row["fromFrame"],row["toFrame"])
        if key in seen:
            _fail("one signed marker transition is not repeated evidence")
        native=(row["nativeRole"],row["fromFrame"],row["toFrame"])
        if native in native_pairs or row["role"] in roles and roles[row["role"]]!=row["nativeRole"]:
            _fail("one calibrated native role cannot stand in for another real clip marker")
        seen.add(key)
        native_pairs.add(native)
        roles[row["role"]]=row["nativeRole"]
    if set(roles)!={"hair","ribbon"} or len(set(roles.values()))!=2:
        _fail("both simultaneously active Motion clips need independent original pigment markers")
    if "reappearingPaint" in ref:
        paint=ref["reappearingPaint"]
        if not isinstance(paint,list) or not 1<=len(paint)<=64:
            _fail("independent original reappearance must nominate a bounded nonempty set of actual sampled pixels")
        seen_ids=set();last=None
        for probe in paint:
            if (not isinstance(probe,dict) or set(probe)!={"id","region","originalOccluder","hiddenFrame","frame","pixelIndex",
                    "originalPixel","minimumOriginalColorChange","maximumVisibleRgbaError"}
                    or any(not _label(probe[k]) or len(probe[k].encode("utf-8"))>256 for k in ("id","region","originalOccluder"))
                    or probe["id"] in seen_ids or probe["region"]==probe["originalOccluder"]
                    or any(type(probe[k]) is not int for k in ("hiddenFrame","frame","pixelIndex","minimumOriginalColorChange","maximumVisibleRgbaError"))
                    or not 0<=probe["hiddenFrame"]<probe["frame"]<120 or not 0<=probe["pixelIndex"]<1600*2400
                    or not 0<=probe["maximumVisibleRgbaError"]<=32
                    or not probe["maximumVisibleRgbaError"]<probe["minimumOriginalColorChange"]<=255
                    or not isinstance(probe["originalPixel"],list) or len(probe["originalPixel"])!=2
                    or any(type(x) is not int for x in probe["originalPixel"])
                    or not 0<=probe["originalPixel"][0]<1600 or not 0<=probe["originalPixel"][1]<2400):
                _fail("exact independently frozen registered original and visible output pixels are required")
            address=(probe["frame"],probe["pixelIndex"])
            if last is not None and address<=last:
                _fail("independent reappearance checks need distinct ordered actual addresses")
            seen_ids.add(probe["id"]);last=address
    return ref


def projector(reference,original,budget):
    """Project only the small independently nominated actual raster domains."""
    index={}
    for ordinal,row in enumerate(reference["features"]):
        for endpoint,key in enumerate(("fromFrame","toFrame")):
            regions=row["originalRegions"] if original else row["outputRegions"]
            index.setdefault(row[key],[]).append((ordinal,endpoint,regions[endpoint],row))
    def capture(frame_number,frame):
        if (frame["width"],frame["height"])!=(1600,2400):
            _fail("actual original and both exported motion rasters need the fixed D24 flat canvas")
        rgba=memoryview(frame["rgba"])
        if len(rgba)!=1600*2400*4:
            _fail("actual independent decoder omitted the observed RGBA raster")
        result={}
        for ordinal,endpoint,rect,row in index.get(frame_number,()):
            x0,y0,x1,y1=rect
            with reserved(budget,(x1-x0)*(y1-y0)*256):
                budget.charge(work=(x1-x0)*(y1-y0)*32)
                occupied=set()
                for y in range(y0,y1):
                    for x in range(x0,x1):
                        i=(y*1600+x)*4
                        if (rgba[i+3]>=row["minimumAlpha"] and all(
                                abs(rgba[i+k]-row["marker"][k])<=row["maximumChannelError"] for k in range(3))):
                            if x in (x0,x1-1) or y in (y0,y1-1):
                                _fail("an actual marker is cropped by its independently selected search region")
                            occupied.add((x,y))
                count=len(occupied)
                if not row["minimumPixels"]<=count<=row["maximumPixels"]:
                    _fail("the actual raster marker is missing or exceeds its calibrated isolated size")
                cx=sum(x for x,_ in occupied);cy=sum(y for _,y in occupied)
                frontier=[occupied.pop()]
                while frontier:
                    x,y=frontier.pop();budget.charge(work=4)
                    for neighbor in ((x-1,y),(x+1,y),(x,y-1),(x,y+1)):
                        if neighbor in occupied:
                            occupied.remove(neighbor);frontier.append(neighbor)
                if occupied:
                    _fail("multiple distinct pigment marks cannot substitute one visible endpoint")
                result[f"{ordinal}/{endpoint}"]=[cx,cy,count]
        return result
    return capture


def paint_projector(reference,original,budget):
    """Copy only actual selected conventional RGBA bytes, not producer pigment."""
    index={}
    for ordinal,row in enumerate(reference.get("reappearingPaint",())):
        if original:
            source=row["originalPixel"][1]*1600+row["originalPixel"][0]
            index.setdefault(row["hiddenFrame"],[]).append((f"{ordinal}/before",source))
            index.setdefault(row["frame"],[]).append((f"{ordinal}/visible",source))
        else:
            index.setdefault(row["frame"],[]).append((f"{ordinal}/visible",row["pixelIndex"]))
    def actual(frame_number,frame):
        nominated=index.get(frame_number,())
        if not nominated:
            return {}
        rgba=memoryview(frame["rgba"])
        if (frame["width"],frame["height"])!=(1600,2400) or len(rgba)!=1600*2400*4:
            _fail("reappearance checks need the actual full independent output raster at every nominated pixel")
        budget.charge(work=len(nominated)*12)
        return {key:list(rgba[4*pixel:4*pixel+4]) for key,pixel in nominated}
    return actual


def compare_reappearing_paint(reference,original,apng,ugoira,budget):
    def sample(frames,i,key):
        raw=frames[i].get("wp04ReappearingPaintRgba",{}).get(key)
        if not isinstance(raw,list) or len(raw)!=4 or not all(map(_byte,raw)):
            _fail("actual independently reopened reappearance pixel is missing")
        return raw
    result=[]
    for ordinal,row in enumerate(reference.get("reappearingPaint",())):
        budget.charge(work=48)
        frame=row["frame"]
        before=sample(original,row["hiddenFrame"],f"{ordinal}/before")
        visible=sample(original,frame,f"{ordinal}/visible")
        a,z=(sample(frames,frame,f"{ordinal}/visible") for frames in (apng,ugoira))
        contrast=max(abs(i-j) for i,j in zip(before[:3],visible[:3],strict=True))
        actual_error=max(abs(i-j) for i,j in zip(a,visible,strict=True))
        if (before[3]!=255 or visible[3]!=255 or a[3]!=255 or z[3]!=255
                or contrast<row["minimumOriginalColorChange"] or a!=z or actual_error>row["maximumVisibleRgbaError"]):
            _fail("both independently decoded exports must reproduce the actually visible original pigment, not the occluder")
        result.append({"id":row["id"],"frame":frame,"pixelIndex":row["pixelIndex"],"independentOriginalVisibleRgba":visible,
            "independentActualPlaybackRgba":a,"observedMaximumRgbaError":actual_error,
            "unseenMaterialRecovered":False,"canonicalAuthorityCreated":False})
    return result


def observe_temporal_reference(reference,apng,ugoira,budget):
    capture=reference["capture"]
    inspect=projector(reference,True,budget)
    paint=paint_projector(reference,True,budget)
    with reserved(budget,capture["maximumBytes"]*3+65536):
        try:
            raw=b64decode(capture["base64"],validate=True)
        except (Error,ValueError) as error:
            raise OwnedFault("incomplete_worked_fixture","D24 held-out original video has malformed octets") from error
        budget.charge(work=len(raw)*3)
        if not 1<=len(raw)<=capture["maximumBytes"] or sha256(raw).hexdigest()!=capture["sha256"]:
            _fail("actual independent original capture bytes differ from their protected pin")
        def retained(i,frame):
            return {**{k:v for k,v in frame.items() if k!="rgba"},"wp04TemporalMarks":inspect(i,frame),
                "wp04ReappearingPaintRgba":paint(i,frame)}
        with decode_video(raw,budget,maximum_frames=120,maximum_pixels=120*1600*2400,projector=retained) as original:
            if len(original)!=120 or any(rational(f["timestamp"])!=Fraction(i,20) or rational(f["duration"])!=Fraction(1,20)
                                        for i,f in enumerate(original)):
                _fail("the independent reader did not establish the original six-second 20 fps packet clock")
            evidence=[]
            def center(frames,frame,id):
                row=frames[frame].get("wp04TemporalMarks",{}).get(id)
                if not isinstance(row,list) or len(row)!=3 or any(type(v) is not int for v in row) or row[2]<=0:
                    _fail("an actual independently measured centroid is missing")
                return Fraction(row[0],row[2]),Fraction(row[1],row[2])
            for slot,row in enumerate(reference["features"]):
                budget.charge(work=512)
                def displacement(frames):
                    first=center(frames,row["fromFrame"],f"{slot}/0")
                    last=center(frames,row["toFrame"],f"{slot}/1")
                    return tuple(z-a for a,z in zip(first,last,strict=True))
                expected=displacement(original)
                a,z=map(displacement,(apng,ugoira))
                maximum=row["maximumDisplacementError"]**2
                distance=lambda x:sum(t*t for t in x)
                if (a!=z or distance(expected)<=maximum or sum(i*j for i,j in zip(a,expected,strict=True))<=0
                        or distance(i-j for i,j in zip(a,expected,strict=True))>maximum):
                    _fail("decoded Motion has no matching independent displacement or direction in both actual formats")
                evidence.append({"role":row["role"],"fromFrame":row["fromFrame"],"toFrame":row["toFrame"],
                    "originalDisplacement":[[v.numerator,v.denominator] for v in expected],
                    "bothPlaybackDisplacements":[[v.numerator,v.denominator] for v in a]})
            reappearance=compare_reappearing_paint(reference,original,apng,ugoira,budget)
    return {"witnessId":reference["id"],"captureSha256":capture["sha256"],"independentTransitions":evidence,
        "independentlyObservedReappearingPaint":reappearance}
