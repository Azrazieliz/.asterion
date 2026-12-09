"""D05 independently observed shared-root native motion, actual colors and rejection."""
from fractions import Fraction
import math
import re
from .conformance import rational
from .contracts import OwnedFault
from .native_experiments import exact_pointer
from .wp04_continuous_observation import observe_spatial_contact, observe_spatial_separation


def fail(message, **details):
    raise OwnedFault("incomplete_worked_fixture", message, **details)


def _values(row,expected,bound):
    if (not isinstance(row,list) or len(row)!=len(expected) or
            any(type(v) not in (int,float) or not math.isfinite(v) or abs(v-z)>bound
                for v,z in zip(row,expected,strict=True))):
        fail("D05 actual original Motion coefficient does not match the independent calibration")


def _driver(row,period,amount,units):
    if (not isinstance(row,dict) or row.get("basis")!="harmonic" or row.get("units")!=units
            or rational(row.get("period"))!=period or not isinstance(row.get("harmonics"),list)
            or len(row["harmonics"])!=1):
        fail("D05 exact retained Motion evidence does not expose the original typed harmonic driver")
    term=row["harmonics"][0]
    vector=term.get("sin") if isinstance(term,dict) else None
    if not isinstance(vector,list) or not vector or term.get("order")!=1:
        fail("D05 actual source Motion harmonic is absent")
    _values(row.get("offset"),[0.]*len(vector),1e-12)
    _values(term.get("cos"),[0.]*len(vector),1e-12)
    if not any(type(v) in (float,int) and math.isclose(v,amount,rel_tol=0.,abs_tol=1e-12) for v in vector):
        fail("D05 original independent Motion amplitude differs from its calibrated source")


def _rgba(native,name,pointer,width,height,budget):
    value=exact_pointer(native["steps"][name]["result"],pointer)
    if isinstance(value,dict):
        value=value.get("nativeBytes")
    if not isinstance(value,list) or len(value)!=width*height*4:
        fail("D05 actual scoped renderer did not return the original bounded RGBA canvas", step=name)
    budget.charge(work=len(value))
    if any(type(n) is not int or not 0<=n<=255 for n in value):
        fail("D05 native renderer returned non-byte channels", step=name)
    return value


def observe_shared_motion(native,truth,budget):
    from .checkpoint19_wp04_scenarios import _d10_timeline
    keys={"breath","wind","restScene","timeline","geometry","motionVerification","indices","tolerances",
          "raster","surfaceWitnesses"}
    if not isinstance(truth,dict) or set(truth)!=keys:
        fail("D05 needs independently frozen Character, motion, contact and renderer observations")
    steps=native["steps"]
    files=native["files"]
    required={"character":"K01","breathing":"K06","wind":"K06","conflicting":"K06","animation":"E04"}
    for role,profile in required.items():
        budget.charge(work=1)
        if files.get(role,{}).get("profile")!=profile:
            fail("D05 independently enrolled actual file has the wrong derivative", role=role)
    if len({(files[role]["namespace"],files[role]["revision"]) for role in ("breathing","wind","conflicting")})!=3:
        fail("D05 the third source must not alias either actual independent Motion original")
    if (native.get("receiverUnchanged") is not True or native["receiversBefore"]!=native["receiversAfter"]
            or not required.keys()<=native["receiversBefore"].keys()):
        fail("D05 native receiver and clipped sources were not independently observed unchanged")
    _driver(exact_pointer(steps["breathing"]["result"],truth["breath"]),2,.008,"m")
    _driver(exact_pointer(steps["wind"]["result"],truth["wind"]),3,.24,"N")
    solve=steps["solve"]["result"]
    rest=exact_pointer(solve,truth["restScene"])
    anchor=rest.get("nativeCharacterSource",{})
    if (any(anchor.get(f)!=files["character"][f] for f in ("namespace","revision"))
            or anchor.get("receiverTrainingRequired") is not False):
        fail("D05 actual native body does not come from the enrolled compatible Character")
    verified=exact_pointer(solve,truth["motionVerification"])
    sources=verified.get("sources")
    if not isinstance(sources,list) or len(sources)!=2:
        fail("D05 actual solved trajectory did not retain both distinct Motion calls")
    for item,role in zip(sources,("breathing","wind"),strict=True):
        if any(item.get("source",{}).get(f)!=files[role][f] for f in ("namespace","revision")):
            fail("D05 actual Motion result did not consume the exact independent source", role=role)
    if verified.get("complete") is not True or verified.get("coherent") is not True:
        fail("D05 native Motion production did not resolve both source bindings")

    timeline=exact_pointer(solve,truth["timeline"])
    times,states,bindings=_d10_timeline(timeline,budget,(6,))
    indices=truth["indices"]
    tolerances=truth["tolerances"]
    if (not isinstance(indices,list) or len(indices)!=2 or any(type(i) is not int or not 0<=i<len(bindings) for i in indices)
            or indices[0]==indices[1] or any(bindings[i].get("unit")!="m" for i in indices)
            or not isinstance(tolerances,list) or len(tolerances)!=2
            or any(type(q) not in (int,float) or not math.isfinite(q) or not 0<q<.007 for q in tolerances)):
        fail("D05 independent reduced observations do not bind two actual metric channels")
    if Fraction(3,2) not in times:
        fail("D05 actual shared native trajectory lacks the controlled interior clock key")
    omega=2*math.pi/3
    interior=None
    for time,state in zip(times,states,strict=True):
        budget.charge(work=96)
        t=float(time)
        q=.008*math.sin(math.pi*t)
        x=.12*(2*math.sin(omega*t)-omega*math.cos(omega*t))/(4+omega**2)
        qd=.008*math.pi*math.cos(math.pi*t)
        xd=.12*omega*(2*math.cos(omega*t)+omega*math.sin(omega*t))/(4+omega**2)
        actual_pos=[state["coordinates"][i] for i in indices]
        _values(actual_pos,[q,x],tolerances[0])
        _values([state["velocity"][i] for i in indices],[qd,xd],tolerances[1])
        if time==Fraction(3,2):
            interior=[*actual_pos,sum(actual_pos)]
    geom=exact_pointer(solve,truth["geometry"])
    policy=truth["surfaceWitnesses"]
    if not isinstance(policy,dict) or set(policy)!={"clearance","attachment"}:
        fail("D05 independent material contact and nonpenetration policies are both required")
    gap=observe_spatial_separation(geom,times,states,bindings,policy["clearance"],budget)
    contact=observe_spatial_contact(geom,times,states,bindings,policy["attachment"],budget)

    raster=truth["raster"]
    if (not isinstance(raster,dict) or set(raster)!={"width","height","pointer","samples"}
            or any(type(raster[k]) is not int or raster[k]<=0 for k in ("width","height"))
            or not isinstance(raster["samples"],list) or not raster["samples"]):
        fail("D05 needs independently frozen semantic cloth raster readback")
    w,h=raster["width"],raster["height"]
    opening,closing,inside=(_rgba(native,name,raster["pointer"],w,h,budget) for name in ("opening","closing","inside"))
    budget.charge(work=4*w*h)
    if opening!=closing:
        fail("D05 actual independently requested rendered seam is not closed")
    changed=0
    for row in raster["samples"]:
        budget.charge(work=12)
        if not isinstance(row,dict) or set(row)!={"pixel","openingRGBA","insideCycleRGBA"}:
            fail("D05 independent measured semantic cloth pixel is malformed")
        pixel=row["pixel"]
        if (not isinstance(pixel,list) or len(pixel)!=2 or any(type(n) is not int for n in pixel)
                or not 0<=pixel[0]<w or not 0<=pixel[1]<h):
            fail("D05 independent cloth raster pixel falls outside the actual scene")
        at=4*(w*pixel[1]+pixel[0])
        if opening[at:at+4]!=row["openingRGBA"] or inside[at:at+4]!=row["insideCycleRGBA"]:
            fail("D05 actual semantic cloth or shadow color disagrees with original held-out observation")
        changed+=row["openingRGBA"]!=row["insideCycleRGBA"]
    if not changed:
        fail("D05 independent raster observation did not distinguish the original cloth motion")
    failure=steps["adverse"]
    if (failure["observation"].get("expectedFailureObserved") is not True or not failure["result"].get("actualError")
            or failure["result"]["actualError"]!=failure["observation"].get("actualCode")
            or re.search(r"contradictory.*contact|hard.*constraint.*inconsistent|conflicting.*root|clipped hard assignments.*cannot share native coordinate",
                         failure["result"].get("message",""),re.IGNORECASE) is None):
        fail("D05 third Motion did not reach actual incompatible same-root physical constraints")
    return {"period_seconds_and_cycles":[6,3,2],"root_relative_world_at_1_5_metres":interior,
            "actualNonpenetration":gap,"actualMaterialAttachment":contact,"actualRenderedSeam":True,
            "actualChangedSemanticSamples":changed,"thirdSourceConflict":failure["result"]["actualError"]}
