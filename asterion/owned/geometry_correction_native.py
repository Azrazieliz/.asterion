"""Exact pinned editing of E03 native surface regions."""
from .construction_native import and_,or_
from .production_native import length, scoped_request
from .resolver_native import at, bind, branch, compare, const, filter_, function, get, map_, record, require, var


def edit_source_functions(namespace, operation, *, staged_depth=None, stereo=None, character=None, assembly=None):
    edit, handle, prior = map(var, ("edit","handle","prior"))
    ordinary=compare("eq",get(prior,"/surfaceProducer"),const(operation))
    admitted=ordinary if staged_depth is None else or_(ordinary,and_(
        compare("eq",get(prior,"/surfaceProducer"),const(staged_depth)),
        compare("eq",get(prior,"/recoverabilityEvidence/taskBound",False),const(True)),
        compare("eq",get(prior,"/directOriginalDepthConstruction",False),const(True))))
    if stereo is not None:
        admitted=or_(admitted,and_(compare("eq",get(prior,"/surfaceProducer"),const(stereo)),
            compare("ne",get(prior,"/stereoEvidence/calibration",None),const(None))))
    if character is not None:
        admitted=or_(admitted,and_(compare("eq",get(prior,"/surfaceProducer"),const(character)),
            compare("ne",get(prior,"/nativeCharacterSource/candidateDigest",None),const(None)),
            compare("eq",get(prior,"/nativeCharacterSource/receiverTrainingRequired",None),const(False))))
    if assembly is not None:
        admitted=or_(admitted,and_(compare("in",get(prior,"/surfaceProducer"),const([assembly] if isinstance(assembly,str) else assembly)),
            compare("eq",get(prior,"/nativeAssembly/schema",None),const("asterion.native-axis-assembly/1"))))
    return {"surface.closed-original-replay":closed_original_replay(), "surface.edit.source":function(["edit"],bind([
        ("schema",require(compare("eq",get(edit,"/schema"),const("asterion.surface-correction/1")),
            const(True),"typed-local-surface-correction")),
        ("handle",get(edit,"/source")),
        ("owner",require(and_(compare("eq",get(handle,"/namespace"),const(namespace)),
            compare("ne",get(handle,"/revision"),const("self"))),const(True),"exact-earlier-native-surface-revision")),
        ("loaded",{"op":"native.query","request":scoped_request(handle,operation=const("get"),kind=const("objects"),
            id=get(handle,"/object"),pointer=const("/payload"))}),
        ("prior",get(at(require(and_(get(var("loaded"),"/complete"),compare("eq",length(get(var("loaded"),"/records")),const(1))),
            get(var("loaded"),"/records"),"complete-authorized-native-surface-source"),const(0)),"/value")),
    ],require(and_(admitted,
        compare("eq",get(prior,"/exportVerification/state"),const("verified-structure"))),prior,
        "edit-source-must-be-the-actual-structurally-observed-E03-construction")))}

def closed_original_replay():
    """Only an exact, scoped deliberate redesign may retire current depth claims.

    Other original observation components stay active and must be checked
    against the independently reopened conventional geometry on every edit.
    """
    witness, departure, regions = map(var, ("witness","departure","regions"))
    proposed=get(departure,"/components")
    current=map_(get(witness,"/components"),"row",get(var("row"),"/component"))
    targets=map_(regions,"row",get(var("row"),"/component"))
    items=var("components")
    row=var("row")
    reject=filter_(items,"row",compare("eq",and_(compare("in",row,targets),compare("in",row,current)),const(False)))
    active=filter_(get(witness,"/components"),"row",compare("eq",compare("in",get(row,"/component"),items),const(False)))
    selected=bind([
        ("schema_ok",require(and_(
            compare("eq",get(departure,"/schema",None),const("asterion.closed-original-design-departure/1")),
            compare("ne",{"op":"normalize","value":get(departure,"/reason",""),"trim":True},const("")),
            compare("eq",get(witness,"/schema",None),const("asterion.closed-depth-export-evidence/1")),
            compare("eq",get(departure,"/closedWitnessDigest",None),{"op":"digest","value":witness})),
            const(True),"deliberate-closed-original-redesign-requires-exact-current-witness-and-reason")),
        ("components",require(and_(compare("gt",length(proposed),const(0)),
            compare("eq",length({"op":"unique","value":proposed}),length(proposed))),
            proposed,"explicit-distinct-design-departure-components")),
        ("scoped",require(compare("eq",length(reject),const(0)),const(True),
            "can-only-retire-depth-claims-for-explicitly-edited-components")),
        ("remaining",active),
    ],branch(compare("eq",length(var("remaining")),const(0)),const(None),
        record(schema=const("asterion.closed-depth-export-evidence/1"),components=var("remaining"))))
    return function(["witness","departure","regions"],branch(compare("eq",departure,const(None)),witness,selected))
