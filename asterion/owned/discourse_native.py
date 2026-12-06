"""Portable owned causality, protected continuity and semantic parse-back."""
from __future__ import annotations

from .contracts import OwnedFault
from .discourse import NarrativeMemory, plan_schema
from .resolver_native import const,var,record,array,get,at,bind,call,compare,branch,map_,concat,merge,require,function,schema_object
from .production_native import length,arithmetic,integer,native_invocation,native_result,uuid_functions,value_functions
from .identification_native import filter_,all_,keys,object_,scoped_request,bounded_array


def causal_functions():
    functions={}
    functions["current_facts"]=function(["memory","time"],filter_({"op":"entries","value":get(var("memory"),"/assertions")},"pair",bind([
        ("fact",at(var("pair"),const(1))),
    ],{"op":"and","items":[compare("le",get(var("fact"),"/start",0),var("time")),
        branch(compare("eq",get(var("fact"),"/end",None),const(None)),const(True),compare("gt",get(var("fact"),"/end"),var("time")))]})))
    functions["claim_holds"]=function(["claim","facts"],bind([
        ("known",filter_(var("facts"),"pair",{"op":"and","items":[compare("eq",get(at(var("pair"),const(1)),"/entity"),get(var("claim"),"/entity")),
            compare("eq",get(at(var("pair"),const(1)),"/property"),get(var("claim"),"/property"))]})),
        ("supported",filter_(var("known"),"pair",{"op":"and","items":[compare("in",get(at(var("pair"),const(1)),"/status"),const(["accepted","observed","inferred"])),
            compare("eq",get(at(var("pair"),const(1)),"/value"),get(var("claim"),"/value"))]})),
        ("contradicted",filter_(var("known"),"pair",{"op":"and","items":[compare("in",get(at(var("pair"),const(1)),"/status"),const(["accepted","observed"])),
            compare("ne",get(at(var("pair"),const(1)),"/value"),get(var("claim"),"/value"))]})),
    ],{"op":"and","items":[compare("gt",length(var("supported")),const(0)),compare("eq",length(var("contradicted")),const(0))]}))
    functions["apply_effect"]=function(["assertions","effect","event","index","protected","entities"],bind([
        ("entity",require(compare("in",get(var("effect"),"/entity"),keys(var("entities"))),get(var("effect"),"/entity"),"actual-effect-referent")),
        ("revised",object_({"op":"entries","value":var("assertions")},"pair",at(var("pair"),const(0)),bind([
            ("old",at(var("pair"),const(1))),
            ("changed",{"op":"and","items":[compare("eq",get(var("old"),"/entity"),var("entity")),compare("eq",get(var("old"),"/property"),get(var("effect"),"/property")),
                compare("eq",get(var("old"),"/end",None),const(None)),compare("ne",get(var("old"),"/value"),get(var("effect"),"/value"))]}),
        ],branch(var("changed"),require({"op":"and","items":[{"op":"not","value":compare("in",at(var("pair"),const(0)),var("protected"))},
            compare("ge",get(var("event"),"/time"),get(var("old"),"/start",0))]},merge(var("old"),record(end=get(var("event"),"/time"))),"protected-canonical-continuity"),var("old"))))),
        ("identity",{"op":"digest","domain":"owned-narrative-effect","value":record(event=get(var("event"),"/id"),index=var("index"),effect=var("effect"))}),
    ],merge(var("revised"),{"op":"object","entries":array(array(var("identity"),merge(var("effect"),record(
        status=const("inferred"),source=get(var("event"),"/id"),start=get(var("event"),"/time"),end=const(None),authority=const("original-narrative-construction")))))})))
    functions["apply_event"]=function(["state","event","protected"],bind([
        ("memory",get(var("state"),"/memory")),
        ("valid",require({"op":"and","items":[{"op":"not","value":compare("in",get(var("event"),"/id"),keys(get(var("memory"),"/events")))},
            compare("ge",get(var("event"),"/time"),get(var("state"),"/lastTime")),compare("ge",get(var("event"),"/duration"),const(0)),
            compare("in",get(var("event"),"/viewpoint"),keys(get(var("memory"),"/entities"))),
            all_(get(var("event"),"/participants"),"entity",compare("in",var("entity"),keys(get(var("memory"),"/entities")))),
            all_(get(var("event"),"/causes"),"cause",compare("in",var("cause"),keys(get(var("memory"),"/events")))),
            all_(get(var("event"),"/preconditions"),"claim",call("claim_holds",var("claim"),call("current_facts",var("memory"),get(var("event"),"/time"))))]},const(True),"actual-event-causality-and-continuity")),
        ("assertions",{"op":"fold","value":get(var("event"),"/effects"),"itemName":"effect","initial":get(var("memory"),"/assertions"),
            "body":call("apply_effect",var("acc"),var("effect"),var("event"),var("index"),var("protected"),get(var("memory"),"/entities"))}),
        ("memory",merge(var("memory"),record(assertions=var("assertions"),events=merge(get(var("memory"),"/events"),
            {"op":"object","entries":array(array(get(var("event"),"/id"),var("event")))})))),
    ],record(memory=var("memory"),lastTime=get(var("event"),"/time"),trace=concat(get(var("state"),"/trace"),array(record(
        event=get(var("event"),"/id"),causes=get(var("event"),"/causes"),memory={"op":"digest","domain":"owned-narrative-memory","value":var("memory")}))))))
    functions["apply_plan"]=function(["memory","plan","protected"],bind([
        ("entities",{"op":"fold","value":get(var("plan"),"/entities"),"itemName":"entity","initial":get(var("memory"),"/entities"),
            "body":bind([("id",get(var("entity"),"/id"))],require(branch(compare("in",var("id"),keys(var("acc"))),compare("eq",at(var("acc"),var("id")),var("entity")),const(True)),
                merge(var("acc"),{"op":"object","entries":array(array(var("id"),var("entity")))}),"stable-narrative-entity-identity"))}),
        ("events",get(var("plan"),"/events")),
        ("unique",require(compare("eq",length(var("events")),length({"op":"unique","value":map_(var("events"),"event",get(var("event"),"/id"))})),const(True),"unique-narrative-events")),
    ],{"op":"fold","value":var("events"),"itemName":"event","initial":record(memory=record(entities=var("entities"),assertions=get(var("memory"),"/assertions"),events=get(var("memory"),"/events")),lastTime=const(0),trace=const([])),
        "body":call("apply_event",var("acc"),var("event"),var("protected"))}))
    return functions


def discourse_program(namespace,plan,operations):
    entries={key:operations[name] for key,name in plan["entries"].items()}
    required={"context","plan","plan_context","document","revision","source_decode","claim_tokens","judge","export"}
    if not required<=entries.keys():
        raise OwnedFault("incomplete_plan","Native Writing requires its actual causal and entailment mechanisms")
    calibration=plan["semantic_calibration"]
    if not calibration.get("calibration_revision") or not calibration.get("evidence") or calibration.get("temperature",0)<=0 or not 0<calibration.get("acceptance_probability",0)<1:
        raise OwnedFault("unacquired","Native parse-back requires actual independent calibration")
    from .document_revision_native import revision_functions
    functions={**uuid_functions(),**value_functions(),**causal_functions(),**revision_functions(namespace,entries,plan["revision_limits"])}
    base=plan_schema(NarrativeMemory.from_record({"entities":{},"assertions":{},"events":{}}),**plan["discourse_limits"])
    entity=base["properties"]["entities"]["items"]["properties"]
    properties={key:const(value) for key,value in entity.items() if key!="source"}
    properties["source"]=branch(compare("eq",length(keys(get(var("memory"),"/entities"))),const(0)),const({"type":"null"}),
        record(oneOf=array(const({"type":"null"}),record(enum=keys(get(var("memory"),"/entities"))))))
    functions["plan_schema"]=function(["memory"],schema_object({
        "entities":bounded_array(schema_object(properties),const(plan["discourse_limits"]["maximum_entities"])),
        "events":const(base["properties"]["events"]),"structure":const(base["properties"]["structure"])}))
    functions["judge_claim"]=function(["text","claim","event","context","mask"],bind([
        ("tokens",get(native_invocation(namespace,entries["claim_tokens"],record(captured=record(text=var("text"),claim=var("claim"),time=get(var("event"),"/time")))),"/result/tokens")),
        ("logits",get(native_invocation(namespace,entries["judge"],record(tokens=var("tokens"),native=var("context"),native_mask=var("mask"))),"/result/outputs/logits/values")),
        ("maximum",{"op":"fold","value":var("logits"),"initial":at(var("logits"),const(0)),"body":arithmetic("max",var("acc"),var("item"))}),
        ("weights",map_(var("logits"),"value",arithmetic("exp",arithmetic("div",arithmetic("sub",var("value"),var("maximum")),const(calibration["temperature"]))))),
        ("total",{"op":"fold","value":var("weights"),"initial":const(0),"body":arithmetic("add",var("acc"),var("item"))}),
        ("probabilities",map_(var("weights"),"value",arithmetic("div",var("value"),var("total")))),
        ("winner",{"op":"fold","value":const([0,1,2]),"initial":const(0),"body":branch(compare("gt",at(var("probabilities"),var("item")),at(var("probabilities"),var("acc"))),var("item"),var("acc"))}),
    ],record(claim=var("claim"),event=get(var("event"),"/id"),probabilities=var("probabilities"),
        status=branch(compare("ge",at(var("probabilities"),var("winner")),const(calibration["acceptance_probability"])),at(const(["entailed","contradicted","unknown"]),var("winner")),const("unknown")),
        calibration=const(calibration["calibration_revision"]),canonical_acceptance=const(False),source=const("owned-semantic-inference"))))
    inputs={"op":"input","path":""}
    values=[
        ("source_document",call("revision.source",inputs)),
        ("memory",get(inputs,"/nativeMemory",{"entities":{},"assertions":{},"events":{}})),
        ("memory_handle",get(inputs,"/memoryHandle",None)),
        ("memory",branch(compare("eq",var("memory_handle"),const(None)),var("memory"),bind([
            ("selected",{"op":"native.query","request":scoped_request(var("memory_handle"),operation=const("get"),kind=const("objects"),id=get(var("memory_handle"),"/object"),pointer=get(inputs,"/memoryPointer"))}),
        ],get(require({"op":"and","items":[get(var("selected"),"/complete"),compare("eq",length(get(var("selected"),"/records")),const(1))]},
            at(get(var("selected"),"/records"),const(0)),"actual-pinned-narrative-memory"),"/value")))),
        ("encoded",get(native_invocation(namespace,entries["context"],record(captured_context=record(instruction=get(inputs,"/instruction"),nativeMemory=var("memory"),
            sourceText=branch(compare("eq",var("source_document"),const(None)),const(None),get(var("source_document"),"/text")),
            protected=get(inputs,"/protectedAssertions",[]),protectedSpans=get(inputs,"/protectedSpans",[])))),"/result")),
        ("planned",get(native_invocation(namespace,entries["plan"],record(context_tensor=get(var("encoded"),"/context"),context_mask=get(var("encoded"),"/mask"),value_schema=call("plan_schema",var("memory")))),"/result")),
        ("selected",call("choose",var("planned"),get(inputs,"/seed"),get(inputs,"/deterministic",False))),
        ("plan",get(var("selected"),"/value")),
        ("causal",call("apply_plan",var("memory"),var("plan"),get(inputs,"/protectedAssertions",[]))),
        ("tokens",call("padded_tokens",get(var("selected"),"/tokens"),const(plan["plan_capacity"]))),
        ("condition",get(native_invocation(namespace,entries["plan_context"],record(tokens=var("tokens"),native=get(var("encoded"),"/context"),native_mask=get(var("encoded"),"/mask"))),"/result/outputs")),
        ("revision",branch(compare("eq",var("source_document"),const(None)),const(None),call("revision.realize",get(var("source_document"),"/text"),var("memory"),var("plan"),
            get(inputs,"/protectedSpans",[]),get(inputs,"/instruction"),get(inputs,"/seed"),get(inputs,"/deterministic",False)))),
        ("document",branch(compare("eq",var("revision"),const(None)),bind([
            ("documents",get(native_invocation(namespace,entries["document"],record(context_tensor=get(var("condition"),"/context"),context_mask=get(var("condition"),"/mask"))),"/result")),
        ],call("choose",var("documents"),get(inputs,"/seed"),get(inputs,"/deterministic",False))),record(value=record(text=get(var("revision"),"/text")),tokens=get(var("revision"),"/tokens")))),
        ("text",get(var("document"),"/value/text")),
        ("witnesses",{"op":"fold","value":get(var("plan"),"/events"),"itemName":"event","initial":const([]),
            "body":concat(var("acc"),map_(concat(get(var("event"),"/preconditions"),get(var("event"),"/effects")),"claim",
                call("judge_claim",var("text"),var("claim"),var("event"),get(var("condition"),"/context"),get(var("condition"),"/mask"))))}),
        ("consistent",require(all_(var("witnesses"),"witness",compare("ne",get(var("witness"),"/status"),const("contradicted"))),const(True),"semantic-parse-back-contradiction")),
        ("encoded_output",get(native_invocation(namespace,entries["export"],record(text=var("text"))),"/result")),
        ("result_extent",require(compare("le",{"op":"bytes.length","bytes":get(var("encoded_output"),"/bytes")},const(plan["revision_limits"]["maximum_result_bytes"])),const(True),"complete-document-result-resource-profile")),
    ]
    retained=record(text=var("text"),plan=var("plan"),planTokens=get(var("selected"),"/tokens"),tokens=get(var("document"),"/tokens"),
        narrativeMemory=get(var("causal"),"/memory"),sourceMemory=var("memory"),causalTrace=get(var("causal"),"/trace"),semanticWitnesses=var("witnesses"),
        revision=var("revision"),sourceDocument=var("source_document"),
        seed=get(inputs,"/seed"),ownedOperations=const(entries),empiricalAcceptance=const("pending"))
    return {"schema":"asterion.program/1","numericPolicy":"strict-reference-v1","functions":functions,
        "body":bind(values,native_result("E07",namespace,plan,payload=retained,construction=retained,encoded=var("encoded_output"),format_="txt",medium="media:text"))}
