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
    # Typed calls select the declared exported name, not the internal mechanism UUID.
    producer=plan["production_operation"]
    if producer not in operations:
        raise ValueError("Matched study requires the actual materialized production export")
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
    current_candidate=invoke(Merge(stripped(candidate,C(["namespace","revision"])),R(revision=I("/revision"))))
    current_base=invoke(Merge(stripped(base,C(["namespace","revision"])),R(revision=I("/revision"))))
    prior_base={"op":"native.invoke","request":scoped_request(historical,
        operation=G(historical,"/operation"),expectedContract=C(contract_id),
        inputs=Merge(stripped(base,C(["namespace","revision"])),R(revision=G(historical,"/revision"))))}
    functions["visual.study.retain"]=retain_visual_study_function(profile,namespace)
    own_source=R(namespace=C(namespace),revision=I("/revision"),operation=C(producer))
    left=V("left")
    right=V("right")
    study=L([
        ("controlAdmission",Require(matched,C(True),"actual-matched-visual-study-controls; historical-revision-studies-keep-identical-inputs")),
        ("baselineSource",T(Q("eq",historical,C(None)),own_source,
            Require(Both(Q("eq",G(historical,"/namespace"),C(namespace)),Q("ne",G(historical,"/revision"),I("/revision")),Q("eq",G(historical,"/operation"),C(producer))),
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


def tiled_visual_study_program(profile,namespace,plan,operations):
    """Two complete native tile productions in one authenticated continuation.

    The scheduler owns both sides' streamed artifacts. The first completed
    result remains an unchanged journal descriptor while the second side is
    constructed; neither PNG is read into a symbolic byte tree.
    """
    from .visual_tiling_native import tiled_program
    producer_plan={**plan,"operation":plan["production_operation"],
        "request_defaults":plan["production_request_defaults"]}
    functions,side_stage=tiled_program(profile,namespace,producer_plan,operations,embedded=True)
    context=V("taskContext")
    request=G(context,"/request")
    prior=G(context,"/continuation",C(None))
    changes=G(request,"/changedInputRoles")
    base=V("baseline")
    candidate=V("candidate")
    roles=C(sorted(plan["production_request_contract"]["inputs"]))
    stable=Concat(C(["namespace","revision"]),changes)
    def stripped(value,ignored):
        return Obj(Filter(Entries(value),{"op":"not","value":Q("in",At(V("item"),C(0)),ignored)}))
    def unknown(value):
        return Filter(Entries(value),{"op":"not","value":Q("in",At(V("item"),C(0)),roles)})
    def normalized(side):
        return Call("hires.request",Merge(G(request,"/"+side),R(revision=G(request,"/revision"))))
    actual_changes=Map(changes,R(role=V("item"),before=At(base,V("item")),after=At(candidate,V("item"))))
    matched=Both(Q("eq",Len(unknown(base)),C(0)),Q("eq",Len(unknown(candidate)),C(0)),
        Q("eq",Len(Entries(base)),Len(roles)),Q("eq",Len(Entries(candidate)),Len(roles)),
        Q("eq",G(base,"/seed"),G(request,"/seed")),Q("eq",G(candidate,"/seed"),G(request,"/seed")),
        Q("gt",Len(changes),C(0)),Q("eq",Len({"op":"unique","value":changes}),Len(changes)),
        Q("eq",Len(Filter(changes,Q("in",V("item"),roles))),Len(changes)),
        Q("eq",Len(Filter(changes,Q("in",V("item"),C(["revision","namespace","seed"])))),C(0)),
        Q("eq",Len(Filter(changes,Q("ne",At(base,V("item")),At(candidate,V("item"))))),Len(changes)),
        Q("eq",stripped(base,stable),stripped(candidate,stable)))
    scope={"op":"digest","domain":"owned-matched-high-resolution-study/v1","value":R(entry=G(context,"/entry"),
        production=C(plan["production_operation"]),controls=R(baseline=base,candidate=candidate,changes=changes),
        context=G(context,"/context"),pins=G(context,"/pins"),dependencies=G(context,"/dependencyFingerprints"),
        numericPolicy=G(context,"/numericPolicy"))}
    study_state=V("studyState")
    first=G(study_state,"/firstResult")
    second=G(V("sideStage"),"/nativeState")
    done=Q("eq",G(V("sideStage"),"/status"),C("completed"))
    final=Both(done,Q("eq",G(study_state,"/side"),C(1)))
    def single(rows,predicate,why):
        selected=Filter(rows,predicate)
        return At(Require(Q("eq",Len(selected),C(1)),selected,why),C(0))
    result=V("result")
    functions["study.tiledImage"]={"parameters":["result"],"body":L([
        ("image",single(G(result,"/objects"),Q("eq",G(V("item"),"/id"),
            At(Require(Q("eq",Len(G(result,"/outputs")),C(1)),G(result,"/outputs"),"one-complete-tiled-image"),C(0))),
            "actual-tiled-output-object")),
        ("construction",single(G(result,"/objects"),Q("eq",G(V("item"),"/id"),G(result,"/construction")),
            "actual-tiled-construction-object")),
        ("artifact",single(G(result,"/artifacts"),Q("eq",G(V("item"),"/id"),G(V("image"),"/payload/resource")),
            "actual-tiled-PNG-artifact")),
        ("admission",Require(Both(Q("eq",G(V("artifact"),"/mime"),C("image/png")),
            Q("eq",G(V("artifact"),"/construction"),G(V("construction"),"/id")),
            Q("eq",G(V("image"),"/payload/construction"),G(V("construction"),"/id"))),
            C(True),"actual-tiled-output-and-construction-binding"))],
        R(object=G(V("image"),"/id"),artifact=G(V("artifact"),"/id"),sha256=G(V("artifact"),"/sha256"),
            construction=G(V("construction"),"/id")))}
    comparison=L([
        ("baselineImage",Call("study.tiledImage",first)),
        ("candidateImage",Call("study.tiledImage",second)),
        ("distinct",Require(Both(Q("ne",G(V("baselineImage"),"/object"),G(V("candidateImage"),"/object")),
            Q("ne",G(V("baselineImage"),"/artifact"),G(V("candidateImage"),"/artifact")),
            Q("ne",G(V("baselineImage"),"/construction"),G(V("candidateImage"),"/construction"))),
            C(True),"distinct-native-production-identities")),
        ("studyID",Call("identity",C(namespace),G(request,"/seed"),R(scope=V("studyScope"),role=C("study")))),
        ("study",R(id=V("studyID"),kind=C("Object"),type=C("owned:"+profile+"-visual-study"),
            payload=R(title=G(request,"/instruction"),role=C("executable.mechanisms"),
                comparisons=List(R(label=C("Actual matched high-resolution productions"),
                    reference=G(V("baselineImage"),"/object"),generated=G(V("candidateImage"),"/object"),
                    controls=stripped(base,stable),changedRoles=actual_changes)),
                construction=R(scope=V("studyScope"),baseline=V("baselineImage"),candidate=V("candidateImage"),
                    matchedInputs=R(baseline=base,candidate=candidate),actualChangedInputRoles=changes,
                    sourceTrainingRequired=C(False),journalAuthenticatedArtifacts=C(True)),
                status=C("constructed-unaccepted"),independentAcceptance=C("pending"),
                assessmentRequired=C("separate-independent-frozen-truth-and-actual-output-instruments"))))],
        R(artifacts=Concat(G(first,"/artifacts"),G(second,"/artifacts")),
            objects=Concat(G(first,"/objects"),G(second,"/objects"),List(V("study"))),
            outputs=List(V("studyID")),construction=V("studyID"),state=C("unaccepted-candidate")))
    retained=Map(G(context,"/artifacts/artifacts"),G(V("item"),"/artifact"))
    stage=L([
        ("baseline",normalized("baselineInputs")),("candidate",normalized("candidateInputs")),
        ("admission",Require(matched,C(True),"actual-matched-high-resolution-control-roles")),
        ("studyScope",scope),
        ("studyState",T(Q("eq",prior,C(None)),
            R(schema=C("asterion.high-resolution-study/1"),scope=V("studyScope"),side=C(0),sideContinuation=C(None),firstResult=C(None)),
            Require(Both(Q("eq",G(prior,"/schema"),C("asterion.high-resolution-study/1")),
                Q("eq",G(prior,"/scope"),V("studyScope")),
                Either(Both(Q("eq",G(prior,"/side"),C(0)),Q("eq",G(prior,"/firstResult"),C(None))),
                    Both(Q("eq",G(prior,"/side"),C(1)),Q("ne",G(prior,"/firstResult"),C(None))))),
                prior,"authenticated-high-resolution-study-continuation"))),
        ("studySide",T(Q("eq",G(study_state,"/side"),C(0)),C("baseline"),C("candidate"))),
        ("selectedRequest",T(Q("eq",G(study_state,"/side"),C(0)),base,candidate)),
        ("selectedContinuation",G(study_state,"/sideContinuation")),
        ("sideStage",side_stage),
        ("sideAdmission",Require(Either(done,Q("eq",G(V("sideStage"),"/status"),C("yielded"))),C(True),"actual-tiled-side-stage-status"))],
        R(protocol=C("asterion.continuation/1"),status=T(final,C("completed"),C("yielded")),
            phase=T(final,C("complete-matched-native-image-study"),T(done,C("retained-baseline-complete"),G(V("sideStage"),"/phase"))),
            nativeState=T(final,comparison,R(state=C("matched-native-image-study-in-progress"),
                side=V("studySide"),completedBaseline=Both(done,Q("eq",G(study_state,"/side"),C(0))),
                production=second)),
            continuation=T(final,C(None),T(done,
                Merge(study_state,R(side=C(1),sideContinuation=C(None),firstResult=second)),
                Merge(study_state,R(sideContinuation=G(V("sideStage"),"/continuation"))))),
            retainedArtifacts=retained))
    authentic=Both(Q("eq",I("/protocol"),C("asterion.continuation/1")),
        Q("eq",G(context,"/protocol"),C("asterion.task-context/1")),Q("eq",G(context,"/authenticated"),C(True)),
        Q("eq",G(context,"/entry/mechanism"),C(plan["mechanism_identity"])),
        Q("eq",G(context,"/entry/namespace"),C(namespace)),Q("eq",G(context,"/entry/revision"),G(request,"/revision")),
        Q("eq",request,I("/request")),Q("eq",G(context,"/context"),I("/context")),
        *[Q("eq",G(context,"/task/"+field),I("/task/"+field)) for field in ("id","stage","idempotenceKey")])
    return Program(L([("taskContext",{"op":"native.query","request":C({"operation":"taskContext"})})],
        Require(authentic,stage,"live-host-authenticated-matched-high-resolution-study")),functions)
