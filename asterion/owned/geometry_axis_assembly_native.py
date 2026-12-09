"""Ordinary E03 typed assembly construction, exact clearance and editable GLB."""
from ..knowledge_providers import Both,C,G,I,L,Merge,Program,Q,R,Require,V
from .geometry_surface_native import surface_policy
from .production_native import native_invocation,native_result,uuid_functions


def axis_assembly_program(namespace,plan,operations):
    entries={key:operations[name] for key,name in plan["entries"].items()}
    p=surface_policy(plan["surface_preparation"])
    limits=plan["surface_limits"]
    construction_limits=C({"maximumFaces":min(p["maximumFaces"],limits["faces"]),
        "maximumVertices":min(p["maximumOutputVertices"],limits["vertices"]),
        "maximumComponents":min(p["maximumComponents"],limits["components"]),
        "maximumMaterials":limits["materials"],"maximumRingSegments":limits["faces"]//4})
    policy=C(p)
    def invoke(ident, **inputs):
        return G(native_invocation(namespace,entries[ident],R(**inputs)),"/result")
    body=L([
        ("construction",{"op":"geometry.construct-axis-assembly","request":I("/assembly"),"policy":construction_limits}),
        ("source",G(V("construction"),"/asset")),
        ("prepared",{"op":"geometry.prepare-retained-surface","asset":V("source"),"policy":policy}),
        ("asset",Require(Both(Q("eq",G(V("prepared"),"/state"),C("prepared")),
            Q("eq",G(V("construction"),"/canonicalWrite"),C(False))),G(V("prepared"),"/asset"),
            "actual authorized metric editable assembly and original parts")),
        ("requirements",Merge(G(V("prepared"),"/requirements"),R(radialInterfaces=G(V("construction"),"/radialInterfaces")))),
        ("clearance",{"op":"geometry.verify-radial-interfaces","asset":V("asset"),"requirements":V("requirements"),"policy":policy}),
        ("encoded",invoke("export",media=V("asset"))),
        ("decoded",invoke("export_decode",bytes=G(V("encoded"),"/bytes"))),
        ("same",Require(Q("eq",G(V("encoded"),"/sha256"),G(V("decoded"),"/sourceSha256")),C(True),
            "actual conventional assembly bytes must be independently reopened")),
        ("inspection",{"op":"geometry.verify-export","asset":V("asset"),"decoded":V("decoded"),
            "requirements":V("requirements"),"policy":policy}),
        ("verified",Require(Q("eq",G(V("inspection"),"/state"),C("verified-structure")),V("inspection"),
            "actual independently observed editable construction")),
    ],native_result("E03",namespace,plan,payload=Merge(V("asset"),R(nativeStateRetained=C(True),
            reconstructionStatus=C("authored-editable-metric-assembly"),independentGeometryVerification=C("pending-qualification"))),
        construction=R(asset=V("asset"),surfaceSourceAsset=V("source"),surfaceProducer=C(plan["operation"]),
            surfacePreparation=G(V("prepared"),"/observations"),surfaceRequirements=V("requirements"),
            rigRequirements=C({"components":[],"jointAnchors":[],"poses":[]}),nativeAssembly=I("/assembly"),
            radialInterfaceVerification=V("clearance"),exportVerification=V("verified"),depthSources=C([]),
            canonicalWrite=C(False),learnedProposalUsed=C(False),empiricalAcceptance=C("pending")),
        encoded=V("encoded"),format_="glb",medium="media:mesh",acquisition_state=C("authored_native_assembly_candidate")))
    return Program(body,uuid_functions())
