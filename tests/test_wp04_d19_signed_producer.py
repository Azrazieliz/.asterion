"""Future D19 source fixture: actual private signed matrix-to-Rodrigues revision.

Requires an existing real E04 package, two genuinely enrolled K06 clips and
an explicitly authorized disposable publication grant. No artifact is made
at import time. This fixture is not a replacement for the E04 producer.
"""
from copy import deepcopy
from hashlib import sha256
import json
import os
from pathlib import Path
import shutil
import tempfile
import time

from asterion.knowledge_motion import _rational
from asterion.knowledge_providers import (C,V,I,G,A,Q,R,L,At,List,Len,Require,Program,Both,
                                           ordinary_contract)
from asterion.native_host import NativeLibrary, Fault
from asterion.owned.contracts import Budget, OwnedFault
from asterion.owned.package import native_dispatch_body, construct_digest
from asterion.owned.production_native import scoped_request
from asterion.owned.wp04_d19_signed_replacement import observe_signed_replacement
from asterion.owned.wp04_replacement_observation import observe_motion_replacement


OPERATION="animation.d19-hinge-transform"


def _sum(*values):
    return A("add",*values)


def _mul(*values):
    return A("mul",*values)


def _vector(value):
    return [At(value,C(i)) for i in range(3)]


def _dot(left,right):
    return _sum(*(_mul(a,b) for a,b in zip(left,right,strict=True)))


def _cross(a,b):
    return [A("sub",_mul(a[j],b[k]),_mul(a[k],b[j])) for j,k in ((1,2),(2,0),(0,1))]


def _rotate(axis,point,variant):
    c,s,d=V("cos"),V("sin"),V("oneMinusCos")
    if variant=="matrix":
        x,y,z=axis
        skew=((C(0.),A("neg",z),y),(z,C(0.),A("neg",x)),(A("neg",y),x,C(0.)))
        matrix=List(*(List(*(_sum(_mul(c,C(float(i==j))),_mul(d,axis[i],axis[j]),_mul(s,skew[i][j]))
                            for j in range(3))) for i in range(3)))
        return L([("matrix",matrix)],List(*(_dot(_vector(At(V("matrix"),C(i))),point) for i in range(3))))
    assert variant=="rodrigues"
    return L([("cross",List(*_cross(axis,point))),("dot",_dot(axis,point))],
             List(*(_sum(_mul(c,point[i]),_mul(s,At(V("cross"),C(i))),_mul(d,axis[i],V("dot"))) for i in range(3))))


def owned_program(variant):
    motion=I("/motion")
    present_time=_rational(I("/time"))
    phase_time=_rational(I("/phase"),scale=R(numerator=C(2),denominator=C(1)))
    invocation={"op":"native.invoke","request":scoped_request(motion,operation=G(motion,"/operation"),
        id=G(motion,"/object"),inputs=R(times=List(present_time),start=C(0),end=C(2),receiver=C(None),
         correspondence=C(None),receiverState=C(None),correspondenceState=C(None),
         drivers=List(I("/driver")),periods=C(None)))}
    k,p,t=map(_vector,(I("/axis"),I("/point"),I("/translation")))
    posed=_vector(V("rotated"))
    apply=L([("rotated",_rotate(k,p,variant))],R(
        source=R(namespace=G(motion,"/namespace"),revision=G(motion,"/revision"),
                 object=G(motion,"/object"),lease=G(motion,"/lease")),
        phase=I("/phase"),role=I("/role"),position=List(*(_sum(x,z) for x,z in zip(posed,t,strict=True))),
        velocity=List(*(_mul(component,V("rate")) for component in _cross(k,posed)))))
    validate=Both(*(Q("eq",Len(I("/"+field)),C(3)) for field in ("axis","point","translation")),
                  Q("gt",I("/angleLimitRadians"),C(0.)),
                  Q("eq",I("/role"),C("hinge")),Q("eq",present_time,phase_time))
    table=G(V("call"),"/result/fields")
    return Program(Require(validate,Require(Q("le",A("abs",A("sub",_dot(k,k),C(1.))),C(1e-12)),
        L([("call",invocation),("field",Require(Both(Q("eq",Len(table),C(1)),
            Q("eq",G(V("call"),"/result/state"),C("native-sampled-fields"))),At(table,C(0)),"D19-linked-K06-hinge")),
            ("row",Require(Q("eq",Len(G(V("field"),"/samples")),C(1)),At(G(V("field"),"/samples"),C(0)),"D19-one-native-phase")),
            ("angle",At(G(V("row"),"/value"),C(0))),("rate",At(G(V("row"),"/derivative"),C(0))),
            ("cos",A("cos",V("angle"))),("sin",A("sin",V("angle"))),("oneMinusCos",A("sub",C(1.),V("cos")))],
          Require(Both(Q("eq",G(V("field"),"/id"),I("/driver")),
                       Q("eq",G(V("call"),"/result/source/namespace"),G(motion,"/namespace")),
                       Q("eq",G(V("call"),"/result/source/revision"),G(motion,"/revision")),
                       Q("eq",G(V("call"),"/result/source/object"),G(motion,"/object")),
                       Q("eq",Len(G(V("row"),"/value")),C(1)),Q("eq",Len(G(V("row"),"/derivative")),C(1)),
                       Q("le",A("abs",V("angle")),I("/angleLimitRadians"))),apply,"D19-compatible-hinge-contract")),
        "D19-calibrated-unit-hinge-axis"),"D19-compatible-hinge-role-and-phase"))


def _fixture_update(configuration, expected, target, variant):
    namespace=configuration["namespace"]
    mechanism=configuration["mechanismObject"]
    program=configuration["programObject"]
    assert mechanism.startswith(namespace+":") and program.startswith(namespace+":") and mechanism!=program
    contract=ordinary_contract("animation","d19-hinge-transform",
        ["motion","driver","time","phase","axis","point","translation","angleLimitRadians","role"],
        ["source","phase","role","position","velocity"])
    module=native_dispatch_body(program,max_input_bytes=65536,kernel="native.program")
    body={"chunk":construct_digest(6,module),"kind":6,"bytes":len(module)}
    record={"id":mechanism,"kind":"Mechanism","type":"owned:knowledge-closure",
            "payload":{"contract":contract,"body":body,"program":program,"entry":"run","abi":"asterion.native/1",
                       "imports":["length","read","allocate","write","request"],"mode":"deterministic",
                       "origin":"asterion-developed","effects":[],"acquisitionState":"constructed-native-operator"}}
    addressed={"id":program,"kind":"Object","type":"owned:native-program","payload":owned_program(variant)}
    request=deepcopy(configuration["publication"])
    request.update(path=str(target),namespace=namespace,profile="E04",expectedRevision=expected,
        records={"objects":{program:addressed},"mechanisms":{mechanism:record}},
        chunks=[{"kind":6,"bytes":list(module),"expectedSha256":sha256(module).hexdigest()}],
        ownedRoots=[body["chunk"]],evidenceRoots=[],validationReceipts=[],
        exports={OPERATION:{"object":mechanism,"contract":contract,"policy":deepcopy(configuration["exportPolicy"]),
                            "closureRoots":[{"table":"objects","id":program}]}})
    return request


def _pinned_digest(path, cap):
    fingerprint,extent=sha256(),0
    with path.open("rb") as source:
        for copy in iter(lambda:source.read(1<<20),b""):
            extent+=len(copy)
            if extent>cap:
                raise OwnedFault("resource_exhausted","D19 original fixture copy exceeds its source grant")
            fingerprint.update(copy)
    return fingerprint.hexdigest()


def _result(session, clip):
    source=deepcopy(clip["source"])
    # The caller supplies real owner-issued clip authorization. This check
    # never generates a lease ID or widens its namespace/selection.
    attached=session.request(deepcopy(clip["attach"]))
    assert attached["attached"] is True and all(attached[k]==source[k] for k in ("namespace","revision","lease"))
    return {**source,"generation":attached["generation"],"lease_epoch":attached["lease_epoch"]}


def _invoke(library, target, revision, opts, clip, inputs):
    # Mount only the actual selected original K06 revision on this receiving
    # fixture invocation, not every dependency on the user's computer.
    selected={"path":clip["path"],"revision":clip["source"]["revision"]}
    dependencies=[*opts.get("dependencies",[]),selected]
    with library.open(target, **{**opts,"revision":revision,"dependencies":dependencies}) as session:
        source=_result(session,clip)
        supplied=deepcopy(inputs)
        for key in ("phase","time"):
            value=supplied[key]
            if isinstance(value,list):
                supplied[key]={"numerator":value[0],"denominator":value[1]}
        query={"method":"nativeInvoke","operation":OPERATION,
               "inputs":{**supplied,"motion":source},"budget":opts["budget"]}
        return session.request(query)


def test_d19_future_producer_replaces_the_actual_signed_receiver_program():
    from types import SimpleNamespace
    source=os.environ.get("ASTERION_WP04_D19_PRODUCER_CASE")
    if not source:
        raise OwnedFault("unacquired_acceptance_case","D19 real private E04 and K06 case is not enrolled")
    case=json.loads(Path(source).read_text(encoding="utf-8"))
    if (case.get("schema")!="asterion.wp04.d19-producer/1" or case.get("executionAuthorized") is not True
            or case.get("testPublicationGrant") is not True):
        raise OwnedFault("execution_not_authorized","D19 requires authorized private fixture publication and execution")
    library=NativeLibrary(case["nativeLibrary"])
    original=Path(case["existingE04"])
    clips={role:case["clips"][role] for role in ("motion","unfamiliar")}
    original_paths={role:Path(clip["path"]) for role,clip in clips.items()}
    for role,clip in clips.items():
        assert _pinned_digest(original_paths[role],case["maximumSourceBytes"])==clip["sha256"]
    assert _pinned_digest(original,case["maximumSourceBytes"])==case["existingE04Sha256"]
    assert (clips["motion"]["source"]["namespace"],clips["motion"]["source"]["revision"]) != (
        clips["unfamiliar"]["source"]["namespace"],clips["unfamiliar"]["source"]["revision"])
    with tempfile.TemporaryDirectory(dir=case["scratchRoot"],prefix="private-d19-") as directory:
        root=Path(directory)
        active=root/"e04.asterion"
        shutil.copyfile(original,active)
        old=library.construct(_fixture_update(case,case["existingE04Revision"],active,"matrix"))
        predecessor=root/"retained-e04.asterion"
        shutil.copyfile(active,predecessor)
        new=library.construct(_fixture_update(case,old["revision"],active,"rodrigues"))
        budget=Budget(**case["observationBudget"])
        paths={"animation":active,"predecessor":predecessor}
        revisions={"animation":new["revision"],"predecessor":old["revision"]}
        profiles={role:SimpleNamespace(namespace=case["namespace"],options=case["publication"]) for role in paths}
        signed=observe_signed_replacement(paths,revisions,profiles,OPERATION,budget,
                 case["readGrant"],time.monotonic()+case["wallSeconds"])
        assert signed["active"]["body"]==signed["predecessor"]["body"]
        assert signed["active"]["programPayloadSha256"]!=signed["predecessor"]["programPayloadSha256"]
        actual_paths={**paths,**original_paths}
        actual_closures={role:_pinned_digest(path,case["maximumSourceBytes"]) for role,path in actual_paths.items()}
        for role,clip in clips.items():
            assert actual_closures[role]==clip["sha256"]
        steps={}
        for stage,target,revision,clip,args in (
            ("before",predecessor,old["revision"],clips["motion"],case["known"]),
            ("after",active,new["revision"],clips["motion"],case["known"]),
            ("unfamiliar",active,new["revision"],clips["unfamiliar"],case["novel"]),
            ("history",active,old["revision"],clips["motion"],case["known"])):
            result=_invoke(library,target,revision,case["opening"],clip,args)
            steps[stage]={"result":result,"observation":{"operation":"nativeInvoke","nativeReceipt":result["receipt"]}}
        steps["d19-signed-replacement"]={"result":signed,"observation":{"operation":"independent_signed_export_replacement"}}
        bad={**case["known"],"role":"incompatible-grant"}
        try:
            _invoke(library,active,new["revision"],case["opening"],clips["motion"],bad)
        except Fault as fault:
            assert fault.code==case["expectedRejectedCode"]
            steps["adverse"]={"result":{"actualError":fault.code,"message":str(fault)},
                             "observation":{"expectedFailureObserved":True,"actualCode":fault.code}}
        else:
            raise AssertionError("D19 actual incompatible role unexpectedly dispatched")
        # Use actual byte fingerprints for all immutable representations,
        # including both foreign sources, rather than a candidate success bit.
        files={role:{"namespace":case["namespace"],"profile":"E04","revision":revisions[role]} for role in paths}
        files.update({role:{**clip["source"],"profile":"K06"} for role,clip in clips.items()})
        truth={"pointers":{stage:"/result" for stage in ("before","after","unfamiliar","history")},
               "phase":[1,8],"role":"hinge","maximumPositionError":case["positionError"],
               "maximumVelocityError":case["velocityError"],"unfamiliar":case["independentNovelWitness"]}
        native={"files":files,"steps":steps,"receiverUnchanged":True,"receiversBefore":actual_closures,
                "receiversAfter":{role:_pinned_digest(path,case["maximumSourceBytes"]) for role,path in actual_paths.items()}}
        measured=observe_motion_replacement(native,truth,budget)
        assert measured["actualSignedMechanismReplacement"]["actualNativeDispatchComparisons"]==4
        assert _pinned_digest(original,case["maximumSourceBytes"])==case["existingE04Sha256"]
