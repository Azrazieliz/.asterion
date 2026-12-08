"""Matched E01/E02 production studies over actual owned image results.

Both sides invoke existing production operations. A historical baseline is
an explicitly leased compatible operation, not a second local model. Results
retain exact PNG artifacts, actual constructions and complete control records.
Independent acceptance remains the existing independently owned instrument
and frozen-truth workflow; a study is never its own release witness.
"""
from __future__ import annotations

from ..knowledge_providers import C,V,I,G,Q,R,L,T,At,List,Call,Map,Filter,Len,Merge,Concat,Both,Either,Require,Entries,Obj,Program
from .production_native import uuid_functions,scoped_request


def retain_visual_study_function(profile,namespace):
    """Retain authenticated producer artwork and construction in the study owner."""
    def stripped(value,roles):
        return Obj(Filter(Entries(value),{"op":"not","value":Q("in",At(V("item"),C(0)),roles)}))
    reply=V("reply")
    result=V("result")
    source_object=V("sourceObject")
    artifacts=G(result,"/artifacts")
    objects=G(result,"/objects")
    def unique_match(rows,predicate,why):
        selected=Filter(rows,predicate)
        return At(Require(Q("eq",Len(selected),C(1)),selected,why),C(0))
    identity=lambda role,value:Call("identity",C(namespace),I("/seed"),
        R(study=V("scope"),side=V("side"),role=C(role),actual=value))
    artifact=V("artifact")
    local_render=L([
        ("result",G(reply,"/result")),
        ("sourceObject",unique_match(objects,Q("eq",G(V("item"),"/id"),
            At(Require(Q("eq",Len(G(result,"/outputs")),C(1)),G(result,"/outputs"),"one-complete-native-image-output"),C(0))),
            "actual-native-produced-image-object")),
        ("sourceConstruction",unique_match(objects,Q("eq",G(V("item"),"/id"),G(result,"/construction")),
            "actual-retained-native-construction")),
        ("artifact",unique_match(artifacts,Q("eq",G(V("item"),"/id"),G(source_object,"/payload/resource")),
            "actual-produced-conventional-image-artifact")),
        ("admission",Require(Both(Q("eq",G(artifact,"/mime"),C("image/png")),
            Q("eq",G(source_object,"/payload/construction"),G(V("sourceConstruction"),"/id")),
            Q("eq",G(artifact,"/construction"),G(V("sourceConstruction"),"/id")),
            Q("eq",{"op":"bytes.sha256","bytes":G(artifact,"/bytes")},G(artifact,"/sha256"))),
            C(True),"actual-complete-PNG-and-native-construction-binding")),
        ("resource",identity("resource",G(artifact,"/sha256"))),
        ("object",identity("image",G(source_object,"/id"))),
        ("construction",identity("construction",G(V("sourceConstruction"),"/id"))),
        ("provenance",R(source=V("source"),sourceObject=G(source_object,"/id"),sourceConstruction=G(V("sourceConstruction"),"/id"),
            sourceArtifact=G(artifact,"/id"),sha256=G(artifact,"/sha256"),
            invocation=G(reply,"/receipt"),dependencies=G(reply,"/dependencies",C([]))))],
        R(id=V("object"),artifact=R(id=V("resource"),bytes=G(artifact,"/bytes"),mime=C("image/png"),sha256=G(artifact,"/sha256"),
            filename=C("visual-study.png"),construction=V("construction")),
          objects=List(R(id=V("object"),kind=C("Object"),type=C("owned:"+profile+"-study-image"),
            payload=Merge(stripped(G(source_object,"/payload"),C(["resource","exports","construction","role"])),
                R(title=V("side"),resource=V("resource"),construction=V("construction"),mime=C("image/png"),
                    exports=List(R(format=C("png"),resource=V("resource"),filename=C("visual-study.png"))),
                    originalProduction=V("provenance")))),
            R(id=V("construction"),kind=C("Object"),type=C("owned:"+profile+"-study-construction"),
                payload=R(actual=G(V("sourceConstruction"),"/payload"),originalProduction=V("provenance")))),
          provenance=V("provenance")))
    return {"parameters":["reply","source","side","scope"],"body":local_render}


def visual_study_program(profile,namespace,plan,operations):
    producer=operations[plan["production_operation"]]
    contract_id=plan["production_contract"]
    functions=uuid_functions()
    base=I("/baselineInputs")
    candidate=I("/candidateInputs")
    historical=I("/baselineSource")
    changes=I("/changedInputRoles")
    def stripped(value,roles):
        return Obj(Filter(Entries(value),{"op":"not","value":Q("in",At(V("item"),C(0)),roles)}))
    revision_roles=C(["revision","namespace"])
    stable_roles=Concat(revision_roles,changes)
    both_inputs=R(baseline=base,candidate=candidate)
    actual_changes=Map(changes,R(role=V("item"),before=At(base,V("item")),after=At(candidate,V("item"))))
    same_controls=Q("eq",stripped(base,stable_roles),stripped(candidate,stable_roles))
    matched=Both(same_controls,Q("eq",Len({"op":"unique","value":changes}),Len(changes)),
        Q("eq",Len(Filter(changes,Q("in",V("item"),C(["revision","namespace","seed"])))),C(0)),
        Q("eq",Len(Filter(changes,Q("ne",At(base,V("item")),At(candidate,V("item"))))),Len(changes)),
        T(Q("eq",historical,C(None)),Q("gt",Len(changes),C(0)),Q("eq",Len(changes),C(0))))
    invoke=lambda inputs:{"op":"native.invoke","request":R(namespace=C(namespace),revision=C("self"),
        operation=C(producer),expectedContract=C(contract_id),inputs=inputs)}
    current_candidate=invoke(Merge(candidate,R(namespace=C(namespace),revision=I("/revision"))))
    current_base=invoke(Merge(base,R(namespace=C(namespace),revision=I("/revision"))))
    prior_base={"op":"native.invoke","request":scoped_request(historical,
        operation=G(historical,"/operation"),expectedContract=C(contract_id),
        inputs=Merge(base,R(namespace=G(historical,"/namespace"),revision=G(historical,"/revision"))))}
    functions["visual.study.retain"]=retain_visual_study_function(profile,namespace)
    own_source=R(namespace=C(namespace),revision=I("/revision"),operation=C(producer))
    left=V("left")
    right=V("right")
    study=L([
        ("controlAdmission",Require(matched,C(True),"actual-matched-visual-study-controls; historical-revision-studies-keep-identical-inputs")),
        ("baselineSource",T(Q("eq",historical,C(None)),own_source,
            Require(Both(Q("eq",G(historical,"/namespace"),C(namespace)),Q("ne",G(historical,"/revision"),I("/revision"))),
                historical,"actual-pinned-historical-revision-of-the-same-producer"))),
        ("scope",{"op":"digest","domain":"actual-matched-visual-production-study/v1","value":R(profile=C(profile),
            producer=own_source,baseline=V("baselineSource"),inputs=both_inputs,changedRoles=changes,seed=I("/seed"))}),
        ("left",Call("visual.study.retain",T(Q("eq",historical,C(None)),current_base,prior_base),V("baselineSource"),C("Baseline"),V("scope"))),
        ("right",Call("visual.study.retain",current_candidate,own_source,C("Candidate"),V("scope"))),
        ("studyID",Call("identity",C(namespace),I("/seed"),R(scope=V("scope"),role=C("study")))),
        ("study",R(title=I("/instruction"),role=T(Q("eq",historical,C(None)),C("executable.mechanisms"),C("executable.evolution")),
            comparisons=List(R(label=C("Actual matched native image production"),reference=G(left,"/id"),generated=G(right,"/id"),
                controls=stripped(base,stable_roles),changedRoles=actual_changes)),
            construction=R(scope=V("scope"),baseline=G(left,"/provenance"),candidate=G(right,"/provenance"),
                matchedInputs=both_inputs,actualChangedInputRoles=changes,sourceTrainingRequired=C(False)),
            independentAcceptance=C("pending"),status=C("constructed-unaccepted"),
            assessmentRequired=C("separate-independent-frozen-truth-and-actual-output-instruments")))],
        R(artifacts=List(G(left,"/artifact"),G(right,"/artifact")),
          objects=Concat(G(left,"/objects"),G(right,"/objects"),List(R(id=V("studyID"),kind=C("Object"),
            type=C("owned:"+profile+"-visual-study"),payload=V("study")))),
          outputs=List(V("studyID")),construction=V("studyID"),state=C("unaccepted-candidate")))
    return Program(study,functions)
