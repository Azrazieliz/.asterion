"""Native E09 recording selection and fitted Character identity transfer.

An actual owned acoustic observation supplies inferred phone alignment and CH
attribution. The adapter verifies its original sample/resource scope, forms
work-disjoint partitions and invokes the file's real vocal fitter. Missing
recordings leave visual Character reconstruction usable and vocally incomplete.
"""
from __future__ import annotations

from ..knowledge_providers import C,V,I,A,Z,Q,R,L,T,At,List,Call,Map,Filter,Fold,Len,Merge,Concat,Both,Either,Require,Range,Entries,Obj,Program,character_voice_contract
from ..knowledge_vocal_acquisition import compile_vocal_identity
from ..knowledge_vocal_nasal import native_nasal_scope_functions
from .knowledge_reconstruction_native import G,All,Not,Unique,Flat
from .production_native import native_invocation


def compile_character_reconstruction(namespace,plan,operations):
    policy=plan["vocal_policy"]
    f=native_nasal_scope_functions(G) if "nasalBranchAcquisition" in policy else {}
    def define(name,args,body): f[name]={"parameters":args,"body":body}
    vocal=G(G(V("observation"),"/native",{}),"/vocalEvidence",False)
    define("character.recording",["source","observation","index","roots"],L([
        ("vocal",vocal),("attribution",G(V("vocal"),"/attribution")),("alignment",G(V("vocal"),"/alignment")),
        ("nasalProbe",Call("character.nasal-probe",V("source"),V("vocal"),V("attribution")) if f else C(None)),
        ("selection",G(V("observation"),"/selection")),("original",G(V("observation"),"/source")),
        ("resource",G(V("source"),"/native/nativeResource/source")),("descriptor",G(V("source"),"/native/nativeResource/descriptor")),
        ("units",G(V("alignment"),"/units")),("start",G(V("selection"),"/start")),("extent",G(V("selection"),"/validExtent")),
        ("provenance",G(V("source"),"/provenance"))],Require(Both(
            Q("eq",G(V("observation"),"/epistemic"),C("owned-inferred-from-observed-source")),Q("eq",G(V("observation"),"/claimsCanonicalTruth"),C(False)),
            Q("eq",G(V("attribution"),"/canonicalIdentity"),I("/objective/identity")),Q("in",G(V("attribution"),"/status"),C(["supported","inferred"])),
            Q("gt",Len(G(V("attribution"),"/speaker")),C(0)),Q("gt",Len(G(V("attribution"),"/releaseScope")),C(0)),
            Q("eq",G(V("alignment"),"/schema"),C("asterion.aligned-vocal-evidence/1")),
            Q("in",G(V("alignment"),"/epistemic"),C(["inferred","independently-observed"])),
            Q("eq",G(V("alignment"),"/sourceSha256"),G(V("source"),"/sha256")),
            Q("eq",G(V("descriptor"),"/sha256"),G(V("source"),"/sha256")),Q("eq",G(V("original"),"/sha256"),G(V("source"),"/sha256")),
            Q("eq",G(V("original"),"/handle"),V("resource")),Q("eq",G(V("selection"),"/coordinateSystem"),C("original-source-index")),
            Q("eq",G(V("selection"),"/paddingIsObserved"),C(False)),Q("eq",G(V("selection"),"/sampleRate"),G(V("alignment"),"/sampleRate")),
            Q("eq",Len(V("start")),C(2)),Q("eq",Len(V("extent")),C(2)),Q("gt",Len(V("units")),C(0)),
            Q("ge",G(V("vocal"),"/channel"),At(V("start"),C(0))),Q("lt",G(V("vocal"),"/channel"),Z("add",At(V("start"),C(0)),At(V("extent"),C(0)))),
            Q("ge",G(At(V("units"),C(0)),"/startSample"),At(V("start"),C(1))),
            Q("le",G(At(V("units"),Z("sub",Len(V("units")),C(1))),"/endSample"),Z("add",At(V("start"),C(1)),At(V("extent"),C(1)))),
            Q("gt",Len(G(V("provenance"),"/source_group")),C(0)),Q("gt",Len(G(V("provenance"),"/work_group")),C(0)),
            All(Concat(G(V("attribution"),"/evidence"),G(V("alignment"),"/evidence")),Q("in",V("item"),V("roots")))),
            R(name={"op":"digest","domain":"native-character-recording","value":List(G(V("source"),"/root"),V("index"))},
                sourceRoot=G(V("source"),"/root"),sha256=G(V("source"),"/sha256"),resource=V("resource"),provenance=V("provenance"),
                attribution=V("attribution"),alignment=Merge(V("alignment"),R(nasalProbe=V("nasalProbe"),
                    evidence=Unique(Concat(G(V("alignment"),"/evidence"),T(Q("eq",V("nasalProbe"),C(None)),C([]),
                        List(G(V("nasalProbe"),"/sourceRoot"))))))),
                channel=G(V("vocal"),"/channel"),
                sampleInterval=List(G(At(V("units"),C(0)),"/startSample"),G(At(V("units"),Z("sub",Len(V("units")),C(1))),"/endSample")),
                evidence=Unique(Concat(List(G(V("source"),"/root")),G(V("attribution"),"/evidence"),G(V("alignment"),"/evidence"),
                    T(Q("eq",V("nasalProbe"),C(None)),C([]),List(G(V("nasalProbe"),"/sourceRoot")))))),
            "actual-CH-recording-attribution-original-sample-scope")))
    recording_probe=G(V("recording"),"/alignment/nasalProbe",None)
    define("character.keys",["recording"],Concat(List(List(C("bytes"),G(V("recording"),"/sha256")),
        List(C("source"),G(V("recording"),"/provenance/source_group")),List(C("work"),G(V("recording"),"/provenance/work_group"))),
        T(Q("eq",recording_probe,C(None)),C([]),List(List(C("bytes"),G(recording_probe,"/sha256")),
            List(C("source"),G(recording_probe,"/sourceGroup")),List(C("work"),G(recording_probe,"/sourceWork"))))))
    intersects=Q("gt",Len(Filter(G(V("group"),"/keys"),Q("in",V("item"),V("keys")))),C(0))
    group_step=L([("keys",Call("character.keys",V("recording"))),
        ("connected",Filter(V("acc"),intersects,"group")),("separate",Filter(V("acc"),Not(intersects),"group"))],
        Concat(V("separate"),List(R(keys=Unique(Concat(V("keys"),Flat(Map(V("connected"),G(V("item"),"/keys"))))),
            members=Concat(List(V("recording")),Flat(Map(V("connected"),G(V("item"),"/members"))))))))
    define("character.partition",["recordings"],L([("groups",Fold(V("recordings"),C([]),group_step,"recording")),
        ("ordered",{"op":"sort","value":V("groups"),"key":{"op":"digest","domain":"native-vocal-work-partition",
            "value":R(seed=I("/seed"),keys={"op":"sort","value":G(V("item"),"/keys")})}})],
        Flat(Map(Range(C(0),Len(V("ordered"))),Map(G(At(V("ordered"),V("index")),"/members"),Merge(V("item"),R(
            partition=T(Q("eq",Z("rem",V("index"),C(2)),C(0)),C("fit"),C("heldout"))))),"index"))))
    selected=Flat(Map(I("/evidence"),L([("observations",G(G(V("source"),"/native",{}),"/observations",[]))],
        Map(Filter(Range(C(0),Len(V("observations"))),Q("ne",G(G(At(V("observations"),V("item")),"/native",{}),"/vocalEvidence",False),C(False))),
            R(source=V("source"),index=V("index"),result={"op":"attempt","value":Call("character.recording",V("source"),At(V("observations"),V("index")),V("index"),V("roots"))}),"index")),"source"))
    missing=R(scope=C("Character vocal knowledge"),status=C("incomplete"),missingObligations=C(["Suitable independently supported vocal identity and playable attributed recordings"]),
        canonicalIdentity=I("/objective/identity"),independentlyAccepted=C(False))
    law=compile_vocal_identity({"policy":policy},fitted_reference="character.vocalIdentity")
    acquired=L([("actual",G(native_invocation(namespace,operations[plan["entries"]["vocal"]],
        R(canonicalIdentity=I("/objective/identity"),recordings=V("recordings"),seed=I("/seed"))),"/result")),
        ("binding",Require(Both(Q("eq",G(V("actual"),"/sourceRevision"),I("/revision")),Q("eq",G(V("actual"),"/canonicalWrite"),C(False))),C(True),"actual-native-vocal-reconstruction-revision")),
        ("hasIdentity",Q("ne",G(V("actual"),"/identityModel"),C(None)))],R(
            fittedKnowledge=T(Either(V("hasIdentity"),Q("gt",Len(G(V("actual"),"/samples")),C(0))),R(**{"character.vocalIdentity":R(schema=C("asterion.native-fitted-knowledge/1"),derivative=C("K01"),
                kind=T(V("hasIdentity"),C("vocal-identity"),C("vocal-samples")),
                value=R(identityModel=G(V("actual"),"/identityModel"),coverage=G(V("actual"),"/coverage")),program=T(V("hasIdentity"),C(law),C(None)),contract=C(character_voice_contract()),resources=G(V("actual"),"/samples"),
                sourceScope=R(sourceRoots=Unique(Flat(Map(V("recordings"),G(V("item"),"/evidence")))),
                    sourceWorks=Unique(Map(V("recordings"),G(V("item"),"/provenance/work_group"))),extractorRevisions=List(I("/revision"))),
                uncertainty=G(V("actual"),"/uncertainty"),independentlyAccepted=C(False))}),C({})),
            derivative=C("K01"),evidence=V("roots"),uncertainty=Concat(G(V("actual"),"/uncertainty"),
                T(V("hasIdentity"),C([]),List(missing)),Map(Filter(V("selected"),Not(G(V("item"),"/result/accepted"))),
                    R(scope=C("vocal observation"),status=C("unsupported"),reason=G(V("item"),"/result/error")))),
            state=T(Either(V("hasIdentity"),Q("gt",Len(G(V("actual"),"/samples")),C(0))),C("fitted-unaccepted-native-knowledge"),C("native-evidence-available-with-missing-vocal-knowledge")),
            sourceRevision=I("/revision"),canonicalWrite=C(False),acquisitionPerformed=C(False)))
    body=L([("roots",Map(I("/evidence"),G(V("item"),"/root"))),("selected",selected),
        ("recordings",Call("character.partition",Map(Filter(V("selected"),G(V("item"),"/result/accepted")),G(V("item"),"/result/value"))))],
        Require(Q("le",Len(V("recordings")),C(policy["maximumRecordings"])),T(Q("gt",Len(V("recordings")),C(0)),acquired,
            R(fittedKnowledge=C({}),derivative=C("K01"),evidence=V("roots"),uncertainty=List(missing),
                state=C("native-evidence-available-with-missing-vocal-knowledge"),sourceRevision=I("/revision"),canonicalWrite=C(False),acquisitionPerformed=C(False))),
            "bounded-native-character-recording-frontier"))
    return Program(body,f)
