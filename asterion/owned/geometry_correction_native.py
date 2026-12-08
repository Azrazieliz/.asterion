"""Exact pinned editing of E03 native surface regions."""
from .construction_native import and_
from .production_native import length, scoped_request
from .resolver_native import at, bind, compare, const, function, get, record, require, var


def edit_source_functions(namespace, operation):
    edit, handle, prior = map(var, ("edit","handle","prior"))
    return {"surface.edit.source":function(["edit"],bind([
        ("schema",require(compare("eq",get(edit,"/schema"),const("asterion.surface-correction/1")),
            const(True),"typed-local-surface-correction")),
        ("handle",get(edit,"/source")),
        ("owner",require(and_(compare("eq",get(handle,"/namespace"),const(namespace)),
            compare("ne",get(handle,"/revision"),const("self"))),const(True),"exact-earlier-native-surface-revision")),
        ("loaded",{"op":"native.query","request":scoped_request(handle,operation=const("get"),kind=const("objects"),
            id=get(handle,"/object"),pointer=const("/payload"))}),
        ("prior",get(at(require(and_(get(var("loaded"),"/complete"),compare("eq",length(get(var("loaded"),"/records")),const(1))),
            get(var("loaded"),"/records"),"complete-authorized-native-surface-source"),const(0)),"/value")),
    ],require(and_(compare("eq",get(prior,"/surfaceProducer"),const(operation)),
        compare("eq",get(prior,"/exportVerification/state"),const("verified-structure"))),prior,
        "edit-source-must-be-the-actual-structurally-observed-E03-construction")))}
