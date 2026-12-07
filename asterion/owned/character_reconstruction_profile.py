"""Install the actual reconstructed voice scope in the native Character.

This changes the retained identity and actual content roles together. Missing
evidence cannot be hidden in a Creator journal while a generated profile claims
an acquired voice. Existing voice claims that need historical retention proof
are rejected for explicit continuation, never silently overwritten.
"""
from ..knowledge_providers import C,V,I,A,Z,Q,R,L,T,At,List,Call,Map,Filter,Fold,Len,Merge,Concat,Both,Either,Require,Range,Entries,Obj
from .knowledge_reconstruction_native import G,All,Not,Unique,Flat


def character_profile_functions():
    f={}
    fit_key="character.vocalIdentity"
    fit=G(V("fits"),"/"+fit_key,{})
    # Typed references have already been bound to target-file semantic IDs.
    identities=G(V("content"),"/character.identity",[])
    bodies=Filter(V("objects"),Q("in",G(V("item"),"/id"),V("identities")))
    samples=Map(G(V("fit"),"/resources",[]),Call("closure.fit-resource-id",Concat(C(fit_key+"/"),G(V("item"),"/name")),C("asset")))
    law_rows=Filter(V("sourceMechanisms"),Q("eq",G(V("item"),"/program"),C({"nativeFitProgram":fit_key})))
    missing_regimes=Map(Filter(G(V("coverage"),"/regimes",[]),Q("in",G(V("item"),"/state"),C(["missing-independent-aligned-evidence","unsupported-acoustic-fit"]))),
        R(role=C("character.voice.regime"),register=G(V("item"),"/register"),state=G(V("item"),"/state"),
            reason=C("The retained independent recordings do not support this vocal regime.")))
    missing=Concat(missing_regimes,
        T(Q("eq",Len(V("samples")),C(0)),List(R(role=C("character.voice.samples"),state=C("missing-evidence"),reason=C("No attributed playable recordings are retained in this revision."))),C([])),
        T(Not(V("hasIdentity")),List(R(role=C("character.voice.mechanisms"),state=C("not-acquired"),reason=C("No acquired Character-owned vocal realization is retained in this revision."))),C([])))
    availability=R(schema=C("asterion.character-vocal-availability/1"),canonicalIdentity=G(I("/objective"),"/identity"),
        state=V("state"),scope=C("currently-retained-authorized-knowledge"),sampleObjects=V("samples"),mechanismObjects=V("mechanisms"),
        sampleCount=Len(V("samples")),playbackAvailable=Q("gt",Len(V("samples")),C(0)),identityRealizationAvailable=V("hasIdentity"),
        identityMechanism=V("public"),constructionComplete=Q("eq",Len(V("missing")),C(0)),missingObligations=V("missing"),
        evidenceScope=G(I("/reconstruction"),"/evidence"),coverage=V("coverage"),unsupportedEvidence=C([]),reason=C(None),independentAcceptance=C("required"),
        summary=T(Q("eq",Len(V("missing")),C(0)),C("Attributed recordings and an owned vocal realization are retained. Independent vocal quality acceptance remains required."),
            T(Q("gt",Len(V("samples")),C(0)),C("Attributed recordings are playable. Vocal identity or some regimes remain incomplete."),
                C("Vocal evidence has not been acquired. Independent visual Character knowledge remains available."))))
    body=L([("fit",fit),("identities",identities),("identityRows",bodies),
        ("hasIdentity",Q("ne",G(G(V("fit"),"/value",{}),"/identityModel",None),C(None))),
        ("samples",samples),("laws",law_rows),
        ("scope",Require(Both(Q("eq",Len(V("identities")),C(1)),Q("eq",Len(V("identityRows")),C(1)),
            Q("eq",G(At(V("identityRows"),C(0)),"/payload/canonicalForm"),G(I("/objective"),"/identity")),
            T(V("hasIdentity"),Q("eq",Len(V("laws")),C(1)),Both(Q("eq",Len(V("laws")),C(0)),
                Q("eq",G(V("operations"),"/character.voice",None),C(None))))),C(True),"actual-native-Character-vocal-model-and-identity")),
        ("public",T(V("hasIdentity"),At(V("ids"),G(At(V("laws"),C(0)),"/key")),C(None))),
        ("mechanisms",T(V("hasIdentity"),List(V("public")),C([]))),
        ("priorClaims",Require(Both(All(G(V("content"),"/character.voice.samples",[]),Q("in",V("item"),V("samples"))),
            All(G(V("content"),"/character.voice.mechanisms",[]),Q("in",V("item"),V("mechanisms")))),C(True),
            "existing-vocal-selections-require-actual-retention-proof-before-replacement")),
        ("coverage",G(G(V("fit"),"/value",{}),"/coverage",{"state":"unassessed","regimes":[]})),
        ("missing",missing),("state",T(Q("eq",Len(V("missing")),C(0)),C("acquired"),T(Either(V("hasIdentity"),Q("gt",Len(V("samples")),C(0))),C("partial"),C("missing-evidence")))),
        ("availability",availability),
        ("voice",R(canonicalIdentity=G(I("/objective"),"/identity"),state=V("state"),samples=V("samples"),mechanisms=V("mechanisms"),
            publicOperation=V("public"),identityOperation=V("public"),availability=V("availability"),coverage=V("coverage"),
            nativeIdentityModel=G(G(V("fit"),"/value",{}),"/identityModel",None),evidence=G(I("/reconstruction"),"/evidence")))],
        R(objects=Map(V("objects"),T(Q("in",G(V("item"),"/id"),V("identities")),Merge(V("item"),R(payload=Merge(G(V("item"),"/payload"),
            R(voice=V("voice"),voiceStatus=G(V("availability"),"/summary"))))),V("item"))),
            content=Merge(V("content"),R(**{"character.voice.samples":V("samples"),"character.voice.mechanisms":V("mechanisms")})),
            operations=T(V("hasIdentity"),Merge(V("operations"),R(**{"character.voice":V("public")})),V("operations")),
            data=Merge(V("data"),R(character=Merge(G(V("data"),"/character",{}),R(voice=V("voice"),
                identity=Merge(G(G(V("data"),"/character",{}),"/identity",{}),R(voice=V("voice"),voiceStatus=G(V("availability"),"/summary"))))))),
            uncertainty=T(Q("gt",Len(V("missing")),C(0)),List(R(scope=C("character.voice"),canonicalIdentity=G(I("/objective"),"/identity"),
                missingObligations=V("missing"),state=V("state"),independentVocalAcceptance=C("incomplete"))),C([]))))
    f["closure.character-voice"]={"parameters":["objects","content","operations","data","fits","sourceMechanisms","ids"],"body":body}
    return f
