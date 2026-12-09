"""Exact original phase evidence for conventional E04 vector pigment."""
from ..knowledge_providers import A,At,Both,C,Call,Concat,Either,Filter,Fold,G,L,Len,List,Map,Q,R,Require,T,V
from .animation_temporal_flow import observation_expression
from .contracts import OwnedFault
from .production_native import scoped_request


def pigmented(motions):
    laws=Map(Filter(motions,Q("eq",G(V("item"),"/effect"),C("pigment"))),
        R(source=G(V("item"),"/source"),driver=G(V("item"),"/driver"),nativeLawDigest=G(V("item"),"/nativeLawDigest")))
    # One signed field can affect several exact source layers; original
    # pigment calibration still names that source law once in roster order.
    return Fold(laws,C([]),T(Q("in",V("item"),V("acc")),V("acc"),Concat(V("acc"),List(V("item")))))


def enroll_vector_paint(flow, actual, extent):
    """The authorized raw-video calibration must also name the E01/K06 work."""
    _,height,width=extent
    result=[]
    for row in flow:
        native=actual[row["original"]["evidenceRoot"]].get("native",{})
        claim=native.get("directVectorPaintCalibration")
        if claim is None:
            continue
        def sha(v):return isinstance(v,str) and len(v)==64 and all(c in "0123456789abcdef" for c in v)
        keys={"schema","drawingDigest","pigmentDrivers","earlier","later","materialRegion","restPixel","minimumColorChange"}
        if (not isinstance(claim,dict) or set(claim)!=keys or claim["schema"]!="asterion.native-vector-paint-calibration/1"
                or not sha(claim["drawingDigest"]) or not isinstance(claim["pigmentDrivers"],list)
                or not 1<=len(claim["pigmentDrivers"])<=64
                or any(not isinstance(v,dict) or set(v)!={"source","driver","nativeLawDigest"}
                    or not sha(v["nativeLawDigest"]) or not isinstance(v["source"],dict) or not isinstance(v["driver"],str)
                    or v["source"].get("namespace") in (None,row["original"]["namespace"])
                    or v["source"].get("revision") in (None,"self") for v in claim["pigmentDrivers"])
                or any(not isinstance(claim[k],str) or not 1<=len(claim[k].encode("utf-8"))<=256
                    for k in ("earlier","later","materialRegion"))
                or not isinstance(claim["restPixel"],list) or len(claim["restPixel"])!=2
                or any(type(x) is not int for x in claim["restPixel"])
                or not 0<=claim["restPixel"][0]<width or not 0<=claim["restPixel"][1]<height
                or type(claim["minimumColorChange"]) is not int or not 1<=claim["minimumColorChange"]<=255):
            raise OwnedFault("invalid_vector_paint_witness","Actual independent Vector phase calibration is malformed")
        probes={p["id"]:p for p in row.get("reappearingPaint",())}
        early,late=probes.get(claim["earlier"]),probes.get(claim["later"])
        if ("resource" not in row["original"] or early is None or late is None or early["frame"]>=late["frame"]
                or early["region"]!=claim["materialRegion"] or late["region"]!=claim["materialRegion"]
                or claim["minimumColorChange"]<=early["maximumVisibleRgbaError"]+late["maximumVisibleRgbaError"]):
            raise OwnedFault("invalid_vector_paint_witness","Two real visible phases must independently resolve the selected original vector material")
        result.append({**{k:row[k] for k in ("id","original","frameCount","frameDelay")},
            "claim":claim,"probes":[early,late]})
    from json import dumps
    canonical=lambda value:dumps(value,sort_keys=True,separators=(",",":"))
    keys=[(v["claim"]["drawingDigest"],canonical(v["claim"]["pigmentDrivers"]),v["frameCount"],canonical(v["frameDelay"])) for v in result]
    if len(set(keys))!=len(keys):
        raise OwnedFault("ambiguous_vector_paint_witness","One exact independent original Vector calibration per drawing, K06 roster and clock")
    return result


def functions(namespace,entries,plan):
    if not plan.get("vector_paint_evidence"):
        return {}
    record=V("calibration")
    original=G(record,"/original")
    access=R(namespace=G(original,"/namespace"),revision=G(original,"/revision"),object=G(original,"/resource"))
    matches=Filter(C(plan["vector_paint_evidence"]),Both(
        Q("eq",G(V("item"),"/claim/drawingDigest"),G(V("pin"),"/sourceDigest")),
        Q("eq",G(V("item"),"/claim/pigmentDrivers"),pigmented(V("motions"))),
        Q("eq",G(V("item"),"/frameCount"),V("count")),Q("eq",G(V("item"),"/frameDelay"),V("delay"))))
    read=L([("matches",matches)],
        T(Q("eq",Len(V("matches")),C(0)),C(None),L([
            ("calibration",At(Require(Q("eq",Len(V("matches")),C(1)),V("matches"),
                "one-exact-original-vector-paint-calibration"),C(0))),
            ("read",observation_expression(namespace,entries["vector_paint_original"],plan["max_input_bytes"],
                record,access,G(original,"/track",C(None)))),
        ],R(calibration=record,raw=G(V("read"),"/observation/reappearingPaint"),source=G(V("read"),"/sourcePin")))))
    witness=V("witness"); calibration=G(witness,"/calibration")
    probe=V("probe"); native=V("native")
    raw=Filter(G(witness,"/raw"),Both(Q("eq",G(V("item"),"/id"),G(probe,"/id")),
        Q("eq",G(V("item"),"/frame"),G(probe,"/frame"))))
    actual=At(Require(Q("eq",Len(raw),C(1)),raw,"independently-streamed-actual-original-visible-vector-pixel"),C(0))
    native_match=Filter(V("samples"),Both(Q("eq",G(V("item"),"/frame"),G(probe,"/frame")),
        Q("eq",G(V("item"),"/pixelIndex"),G(probe,"/pixelIndex"))))
    def max_delta(a,z):
        return A("max",*[A("abs",A("sub",At(a,C(i)),At(z,C(i)))) for i in range(4)])
    phase=L([("native",At(Require(Q("eq",Len(native_match),C(1)),native_match,"actual-retained-vector-pixel-at-enrolled-phase"),C(0))),
        ("originalRgba",G(actual,"/visibleRgba")),("nativeRgba",G(native,"/rgba"))],
        Require(Both(Q("eq",At(V("originalRgba"),C(3)),C(255)),Q("eq",At(V("nativeRgba"),C(3)),C(255)),
            Q("le",max_delta(V("originalRgba"),V("nativeRgba")),G(probe,"/maximumVisibleRgbaError"))),
            R(id=G(probe,"/id"),frame=G(probe,"/frame"),pixelIndex=G(probe,"/pixelIndex"),
                actualRgba=V("nativeRgba"),independentVisibleRgba=V("originalRgba"),
                maximumAllowedRgbaError=G(probe,"/maximumVisibleRgbaError"),
                region=G(calibration,"/claim/materialRegion"),actualRestPixel=G(calibration,"/claim/restPixel"),
                actualK06PixelContribution=Q("ne",V("nativeRgba"),G(native,"/withoutClippedPigmentRgba")),
                restPixelBasis=C("independently-enrolled-drawing-and-source-clock-correspondence"),
                temporalRestMaterial=C(True)),
            "actual-vector-native-rgba-must-match-independent-original-visible-phase"))
    comparison=L([("phases",Map(G(calibration,"/probes"),phase,"probe"))],
        Require(Both(Q("ge",max_delta(G(At(V("phases"),C(0)),"/independentVisibleRgba"),
            G(At(V("phases"),C(1)),"/independentVisibleRgba")),G(calibration,"/claim/minimumColorChange")),
            Either(G(At(V("phases"),C(0)),"/actualK06PixelContribution"),G(At(V("phases"),C(1)),"/actualK06PixelContribution"))),
            R(schema=C("asterion.native-playback-temporal-paint/1"),witnessId=G(calibration,"/id"),
                materialRegion=G(calibration,"/claim/materialRegion"),restPixel=G(calibration,"/claim/restPixel"),
                minimumOriginalColorChange=G(calibration,"/claim/minimumColorChange"),
                independentSourceSha256=G(calibration,"/original/mediaSha256"),
                earlier=At(V("phases"),C(0)),later=At(V("phases"),C(1))),
            "actual-independent-original-vector-paint-phases-must-be-distinguishable"))
    live=L([("original",G(calibration,"/original")),
        ("info",{"op":"native.query","request":scoped_request(G(witness,"/source"),
            operation=C("resourceInfo"),id=G(V("original"),"/resource"))})],
        Require(Both(Q("eq",G(V("info"),"/namespace"),G(V("original"),"/namespace")),
            Q("eq",G(V("info"),"/revision"),G(V("original"),"/revision")),
            Q("eq",G(V("info"),"/info/sha256"),G(V("original"),"/mediaSha256"))),C(True),
            "authentic-original-vector-paint-authority-must-remain-live"))
    return {"vector.paint.observe":{"parameters":["pin","motions","count","delay"],"body":read},
        "vector.paint.compare":{"parameters":["witness","samples"],"body":comparison},
        "vector.paint.live":{"parameters":["witness"],"body":live}}


def addresses(witness):
    return Map(G(witness,"/calibration/probes",C([])),R(frame=G(V("item"),"/frame"),pixelIndex=G(V("item"),"/pixelIndex")))
