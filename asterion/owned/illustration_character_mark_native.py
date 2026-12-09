"""Direct K01 authority on a painted E01 feature and its actual exported pixel."""
from ..knowledge_providers import (A,At,Both,C,Call,Concat,Either,Filter,G,L,Len,List,Map,Merge,Q,R,Require,T,V,Z)
from .production_native import native_invocation, scoped_request


def character_mark_functions(namespace,operations,p):
    def op(name):return "drawing.character-mark."+name
    def invoke(ident,inputs):
        return G(native_invocation(namespace,operations[ident],inputs),"/result")
    source=V("source")
    spec=V("spec")
    native=V("native")
    anchor=V("ownedAnchor")
    scoped=lambda method,inputs:{"op":"native.invoke","request":scoped_request(source,operation=C(method),inputs=inputs)}
    same=lambda reply:Both(Q("eq",G(reply,"/namespace"),G(source,"/namespace")),
                          Q("eq",G(reply,"/revision"),G(source,"/revision")))
    source_mesh=G(spec,"/mesh")
    feature=G(spec,"/feature")
    color=G(V("mark"),"/rgba")
    pose=R(mesh=source_mesh,transforms=G(spec,"/transforms"),frame=G(spec,"/frame"))
    part=V("part")
    face=V("face")
    required_body=G(V("posed"),"/result/native")
    byte_channel=Both(Q("ge",V("item"),C(0)),Q("le",V("item"),C(255)),Q("eq",G({"op":"rational","value":V("item")},"/denominator"),C(1)))
    provenance=L([
        ("source",G(spec,"/source")),
        ("sameFrame",Require(Both(Q("ne",G(source,"/namespace"),C(namespace)),Q("ne",G(source,"/revision"),C("self")),
            Q("eq",G(native,"/frame"),G(spec,"/frame")),Q("eq",G(native,"/units"),C("m"))),C(True),
            "E01-character-mark-needs-a-distinct-read-only-K01-revision-and-same-metric-frame")),
        ("original",scoped("character.geometry",R(mesh=source_mesh))),
        ("posed",scoped("character.deform",pose)),
        ("correspondence",scoped("character.correspondence",R(feature=feature,representation=source_mesh))),
        ("pins",Require(Both(same(V("original")),same(V("posed")),same(V("correspondence")),
            Q("eq",G(V("original"),"/result/mesh"),source_mesh),Q("eq",G(V("posed"),"/result/mesh"),source_mesh),
            Q("eq",G(V("original"),"/result/native/units"),C("m")),
            Q("eq",G(V("original"),"/result/canonicalMutation"),C(False)),
            Q("eq",G(V("posed"),"/result/receiverModified"),C(False)),
            Q("eq",G(V("correspondence"),"/result/receiverModified"),C(False)),
            Q("eq",G(required_body,"/deformation/sourceRevision"),G(source,"/revision")),
            Q("eq",G(required_body,"/faces"),G(V("original"),"/result/native/faces"))),C(True),
            "E01-character-mark-cannot-substitute-a-receiver-or-new-mesh-for-the-owned-deformation")),
        ("markRead",{"op":"native.query","request":scoped_request(source,operation=C("get"),kind=C("objects"),
            id=G(spec,"/markingObject"),pointer=C("/payload"))}),
        ("sourceMark",At(Require(Both(G(V("markRead"),"/complete"),same(V("markRead")),
            Q("eq",Len(G(V("markRead"),"/records")),C(1))),G(V("markRead"),"/records"),
                "exact-read-only-K01-mark-and-palette-record"),C(0))),
        ("mark",G(V("sourceMark"),"/value")),
        ("material",Require(Both(Q("eq",G(V("sourceMark"),"/id"),G(spec,"/markingObject")),
            Q("eq",G(V("mark"),"/feature",G(V("sourceMark"),"/id")),feature),
            Q("eq",G(V("correspondence"),"/result/feature/id"),feature),
            Q("ne",G(V("mark"),"/paletteId"),C("")),Q("eq",Len(color),C(4)),Q("eq",Len(Filter(color,byte_channel)),C(4))),
            G(V("mark"),"/paletteId"),"source-owned-four-channel-character-palette")),
        ("anchors",Filter(G(V("posed"),"/result/anchors"),Both(Q("eq",G(V("item"),"/feature"),feature),
            Q("in",G(V("item"),"/source"),G(V("correspondence"),"/result/correspondences"))))),
        ("ownedAnchor",At(Require(Q("eq",Len(V("anchors")),C(1)),V("anchors"),
            "E01-consumes-one-actual-pinned-K01-anchor-not-its-own-latent-substitute"),C(0))),
        ("faceOrdinal",G(anchor,"/source/locator/triangle")),
        ("paintScope",G(V("mark"),"/paintScope")),
        ("signedFace",Require(Both(Q("eq",G(V("paintScope"),"/schema"),C("asterion.character-oriented-face-paint/1")),
            Q("eq",G(V("paintScope"),"/mesh"),source_mesh),Q("eq",G(V("paintScope"),"/triangle"),V("faceOrdinal")),
            Q("eq",G(V("paintScope"),"/feature"),feature),Q("eq",G(V("paintScope"),"/paletteId"),V("material"))),
            V("faceOrdinal"),"E01 cannot invent a painted footprint from a point-only K01 assertion")),
        ("originalTriangle",At(G(required_body,"/faces"),V("signedFace"))),
        ("positions",Map(V("originalTriangle"),At(G(required_body,"/vertices"),V("item")))),
    ],R(source=R(namespace=G(source,"/namespace"),revision=G(source,"/revision")),feature=feature,mesh=source_mesh,
        material=V("material"),rgba=color,pose=G(anchor,"/position"),vertices=V("positions"),sourceAnatomicalSide=G(V("mark"),"/anatomicalSide"),
        originalCorrespondence=G(anchor,"/source"),firstFaceOrdinal=V("signedFace"),sourcePaintScope=V("paintScope"),receiverModified=C(False)))
    pixel_round=L([("nearest",A("floor",V("v"))),("whole",G({"op":"rational","value":V("nearest")},"/numerator")),
        ("fraction",A("sub",V("v"),V("nearest")))],
        T(Either(Q("gt",V("fraction"),C(.5)),Both(Q("eq",V("fraction"),C(.5)),Q("ne",Z("rem",V("whole"),C(2)),C(0)))),
            Z("add",V("whole"),C(1)),V("whole")))
    base=V("claim")
    coordinate=V("coordinate")
    actual_match=Either(*[Q("eq",G(face,"/vertices"),List(*[At(G(base,"/vertices"),C((i+offset)%3)) for i in range(3)])) for offset in range(3)])
    # Only the actual oriented Character triangle may confer source authority.
    # An E01-authored approximate face can be a visual hypothesis, not proof.
    mounted=L([
        ("claim",Call(op("authority"),V("spec"),native)),
        ("partId",Concat(C("owned-character-mark/"),G(base,"/feature"))),
        ("materialIndex",Len(G(native,"/materials"))),
        ("pigment",Map(G(base,"/rgba"),A("div",V("item"),C(255.)))),
        ("capacity",Require(Both(Q("lt",V("materialIndex"),C(p["maximumMaterials"])),
            Q("lt",Len(G(native,"/parts")),C(p["maximumPatches"])),
            Q("eq",Len(Filter(G(native,"/parts"),Q("eq",G(V("item"),"/id"),V("partId")))),C(0))),
            C(True),"actual-character-painted-face-must-fit-the-owned-E01-scene-capacity")),
        ("material",R(id=G(base,"/material"),bands=List(R(upper=C(1.),color=V("pigment"),role=C("owned-character-palette"))),
            ambient=C(1.),diffuse=C(0.),specular=C(0.),exponent=C(1.),rim=C(0.),rimExponent=C(1.),opacity=C(1.))),
        ("part",R(id=V("partId"),role=C("owned-character-mark"),feature=G(base,"/feature"),vertices=G(base,"/vertices"),
            faces=C([[0,1,2]]),faceSemantics=List(R(role=C("owned-character-mark"),feature=G(base,"/feature"),
                material=G(base,"/material"),materialIndex=V("materialIndex"),opacity=C(1.),
                occludes=Q("eq",G(V("pigment"),"/3"),C(1.)))),originalSource=G(base,"/source"))),
    ],R(native=Merge(native,R(parts=Concat(G(native,"/parts"),List(V("part"))),
        materials=Concat(G(native,"/materials"),List(V("material"))))),claim=Merge(base,R(mountedPart=V("partId")))))
    observed=L([
        ("depth",Call("drawing.projective.depth",G(native,"/camera"),G(base,"/pose"))),
        ("inDepth",Both(Q("ge",V("depth"),G(native,"/camera/near")),Q("le",V("depth"),G(native,"/camera/far")))),
        ("projected",T(V("inDepth"),G(Call("drawing.projective.project",G(native,"/camera"),G(base,"/pose")),"/point"),C(None))),
        ("inside",T(V("inDepth"),Both(Q("ge",G(V("projected"),"/0"),C(0.)),Q("lt",G(V("projected"),"/0"),G(native,"/width")),
            Q("ge",G(V("projected"),"/1"),C(0.)),Q("lt",G(V("projected"),"/1"),G(native,"/height"))),C(False))),
        ("observed",T(V("inside"),Call(op("painted"),base,native,V("projected"),V("encoded")),
            Merge(base,R(visibility=C("occluded"),occlusionCause=T(V("inDepth"),C("outside-frame"),C("camera-depth-plane")),pixel=C(None))))),
    ],V("observed"))
    pixel=L([
        ("image",invoke("drawing_pixel_decode",R(bytes=G(V("encoded"),"/bytes"),points=List(coordinate)))),
        ("matches",Require(Both(Q("eq",G(V("image"),"/sourceSha256"),G(V("encoded"),"/sha256")),
            Q("eq",G(V("image"),"/width"),G(native,"/width")),Q("eq",G(V("image"),"/height"),G(native,"/height")),
            Q("eq",Len(G(V("image"),"/samples")),C(1)),Q("eq",G(V("image"),"/samples/0/point"),coordinate)),C(True),
            "E01-only-observes-the-actual-encoded-drawing-and-native-frame")),
    ],G(V("image"),"/samples/0/rgba"))
    rest=V("triangles")
    included=V("submitted")
    row=V("region")
    # Plane clipping names each projected fragment by {source: full native
    # face ID, piece: ordinal}. Binding the full wrapped ID to the original
    # native face would leave every region in the counterfactual.
    selected=Both(Q("eq",G(row,"/feature",C(None)),G(base,"/feature")),Q("eq",G(row,"/material",C(None)),G(base,"/material")),
        Q("in",G(row,"/sourceFace/source",C(None)),included))
    visible=L([
        ("triangles",Call("drawing.paint.faces",native)),
        ("faces",Filter(rest,Both(Q("eq",G(face,"/original/part"),G(base,"/mountedPart")),
            Q("eq",G(face,"/feature"),G(base,"/feature")),Q("eq",G(face,"/material"),G(base,"/material")),actual_match),"face")),
        ("coordinate",Map(V("point"),Call(op("integer-pixel"),V("item")))),
        ("inRaster",Require(Both(Q("ge",G(coordinate,"/0"),C(0)),Q("lt",G(coordinate,"/0"),G(native,"/width")),
            Q("ge",G(coordinate,"/1"),C(0)),Q("lt",G(coordinate,"/1"),G(native,"/height"))),C(True),
            "projected-character-anchor-needs-a-uniquely-addressed-visible-pixel")),
        ("origin",T(Q("eq",G(native,"/camera/projection"),C("perspective")),G(native,"/camera/origin"),
            Call("style.sub",G(base,"/pose"),Call("style.scale",G(native,"/camera/forward"),
            A("sub",Call("drawing.projective.depth",G(native,"/camera"),G(base,"/pose")),G(native,"/camera/near")))))),
        ("hit",At({"op":"geometry.ray-query","triangles":Map(Filter(rest,G(V("item"),"/occludes")),
                R(id=G(V("item"),"/original"),vertices=G(V("item"),"/vertices"))),
            "rays":List(R(origin=V("origin"),direction=Call("style.sub",G(base,"/pose"),V("origin")),
                minimum=C(0.),maximum=C(1.-p["projectionTolerance"]),exclude=C([])))},C(0))),
    ],T(Q("ne",V("hit"),C(None)),Merge(base,R(visibility=C("occluded"),occlusionCause=C("owned-geometric-occluder"),occluder=V("hit"))),
        L([("submitted",Map(Require(Q("eq",Len(V("faces")),C(1)),V("faces"),
                "E01-visible-mark-must-retain-its-original-oriented-posed-triangle"),G(V("item"),"/id"))),
           ("regions",G(native,"/regions")),
           ("remaining",Filter(V("regions"),Q("eq",selected,C(False)),"region")),
           ("removed",Require(Q("lt",Len(V("remaining")),Len(V("regions"))),V("remaining"),
               "visible-K01-marker-must-be-an-actual-owned-planar-geometry-contribution")),
           ("control",invoke("drawing_export",R(media=Merge(native,R(regions=V("removed")))))),
           ("actualPixel",Call(op("raster-pixel"),native,V("encoded"),coordinate)),
           ("without",Call(op("raster-pixel"),native,V("control"),coordinate)),
        ],Require(Both(Q("eq",V("actualPixel"),G(base,"/rgba")),Q("ne",V("actualPixel"),V("without"))),
            Merge(base,R(visibility=C("visible"),pixel=coordinate,rgba=V("actualPixel"),withoutOwnedFragment=V("without"),
                independentlyDecodedPngSha256=G(V("encoded"),"/sha256"),sameBuffersUsedForFeatureAndSkin=C(True))),
            "actual-E01-pixel-must-come-from-the-bound-original-character-feature"))))
    return {
        op("authority"):{"parameters":["spec","native"],"body":provenance},
        op("integer-pixel"):{"parameters":["v"],"body":pixel_round},
        op("raster-pixel"):{"parameters":["native","encoded","coordinate"],"body":pixel},
        op("painted"):{"parameters":["claim","native","point","encoded"],"body":visible},
        op("mount"):{"parameters":["spec","native"],"body":mounted},
        op("observe"):{"parameters":["claim","native","encoded"],"body":observed},
    }
