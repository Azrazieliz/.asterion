"""Portable owned score, independently retained stems and numerical production."""
from __future__ import annotations

import math
from .contracts import OwnedFault
from .resolver_native import const,var,record,array,get,at,bind,call,compare,branch,map_,concat,merge,require,function
from .production_native import length,arithmetic,integer,native_invocation,native_result,uuid_functions,value_functions,resource_functions
from .identification_native import filter_,all_,keys,object_


def rational(value):return {"op":"rational","value":value}
def time_add(left,right):return {"op":"rational","value":left,"offset":right}


def structural_functions(plan):
    end=const({"numerator":plan["samples"],"denominator":plan["sample_rate"]})
    zero=const({"numerator":0,"denominator":1})
    functions={}
    functions["score_clock"]=function(["score"],bind([
        ("source_ids",map_(get(var("score"),"/sources"),"source",get(var("source"),"/id"))),
        ("events",object_(get(var("score"),"/events"),"event",get(var("event"),"/id"),var("event"))),
        ("unique",require({"op":"and","items":[compare("eq",length(var("source_ids")),length({"op":"unique","value":var("source_ids")})),
            compare("eq",length(keys(var("events"))),length(get(var("score"),"/events")))]},const(True),"unique-sound-source-event-identities")),
        ("events_valid",require(all_(get(var("score"),"/events"),"event",{"op":"and","items":[
            compare("in",get(var("event"),"/source"),var("source_ids")),compare("ge",rational(get(var("event"),"/start")),zero),
            compare("gt",rational(get(var("event"),"/duration")),zero),compare("le",time_add(get(var("event"),"/start"),get(var("event"),"/duration")),end),
            branch(compare("eq",get(var("event"),"/frequency_hz"),const(None)),compare("ne",get(var("event"),"/kind"),const("note")),
                {"op":"and","items":[compare("gt",get(var("event"),"/frequency_hz"),const(0)),compare("lt",get(var("event"),"/frequency_hz"),const(plan["sample_rate"]/2))]}),
            all_(get(var("event"),"/causes"),"cause",branch(compare("in",var("cause"),keys(var("events"))),
                compare("lt",rational(get(at(var("events"),var("cause")),"/start")),rational(get(var("event"),"/start"))),const(False)))]}),const(True),"native-sound-causality-and-clock")),
        ("form_end",{"op":"fold","value":get(var("score"),"/sections"),"itemName":"section","initial":zero,
            "body":require({"op":"and","items":[compare("eq",rational(get(var("section"),"/start")),var("acc")),compare("gt",rational(get(var("section"),"/duration")),zero),compare("gt",get(var("section"),"/tempo_bpm"),const(0))]},
                time_add(var("acc"),get(var("section"),"/duration")),"continuous-native-musical-form")}),
    ],require(compare("eq",var("form_end"),rational(end)),var("score"),"complete-source-form-duration")))
    return functions


def sound_program(namespace,plan,operations):
    entries={key:operations[name] for key,name in plan["entries"].items()}
    required={"context","structure","score_tokens","structure_context","flow","codec","export","mix","master","gain","filter","convolve","resample","impulse_decode"}
    if not required<=entries.keys():raise OwnedFault("incomplete_plan","Sound requires actual owned score, stem and analytic production closures")
    if plan["channels"] not in (1,2):
        raise OwnedFault("incompatible_plan","This stereo pan plan needs an explicit multichannel matrix profile for other source channel counts")
    functions={**uuid_functions(),**value_functions(),**resource_functions(),**structural_functions(plan)}
    functions["effect"]=function(["state","effect"],branch(compare("eq",get(var("effect"),"/operation"),const("biquad")),
        get(native_invocation(namespace,entries["filter"],record(signal=get(var("state"),"/signal"),sampleRate=const(plan["sample_rate"]),
            coefficients=get(var("effect"),"/coefficients"),state=get(var("effect"),"/state",[[0.]*plan["channels"],[0.]*plan["channels"]]))),"/result"),
        require(compare("eq",get(var("effect"),"/operation"),const("convolution")),bind([
            ("raw",call("read_resource",get(var("effect"),"/impulse"))),
            ("decoded",get(native_invocation(namespace,entries["impulse_decode"],record(bytes=get(var("raw"),"/bytes"))),"/result")),
            ("impulse",branch(compare("eq",get(var("decoded"),"/sampleRate"),const(plan["sample_rate"])),get(var("decoded"),"/audio"),
                get(native_invocation(namespace,entries["resample"],record(signal=get(var("decoded"),"/audio"),sourceRate=get(var("decoded"),"/sampleRate"),sampleRate=const(plan["sample_rate"]))),"/result/signal"))),
        ],get(native_invocation(namespace,entries["convolve"],record(signal=get(var("state"),"/signal"),impulse=var("impulse"),sampleRate=const(plan["sample_rate"]))),"/result")),"admitted-native-signal-effect")))
    functions["render_source"]=function(["source","score","context","mask","seed","processing"],bind([
        ("tokens",get(native_invocation(namespace,entries["score_tokens"],record(captured=record(score=var("score"),source=get(var("source"),"/id")))),"/result/tokens")),
        ("condition",get(native_invocation(namespace,entries["structure_context"],record(tokens=var("tokens"),native=var("context"),native_mask=var("mask"))),"/result/outputs")),
        ("initial",{"op":"random","seed":record(seed=var("seed"),source=get(var("source"),"/id")),"stream":"owned-sound-source","shape":const(plan["latent_shape"]),"distribution":"normal"}),
        ("latent",get(native_invocation(namespace,entries["flow"],record(state=var("initial"),native=get(var("condition"),"/context"),native_mask=get(var("condition"),"/mask"),time=const({"shape":[1],"values":[0]}))),"/result/outputs/state")),
        ("signal",get(native_invocation(namespace,entries["codec"],record(latent=var("latent"))),"/result/outputs/media")),
        ("effects",branch(compare("in",get(var("source"),"/id"),keys(var("processing"))),at(var("processing"),get(var("source"),"/id")),const([]))),
        ("processed",{"op":"fold","value":var("effects"),"itemName":"effect","initial":record(signal=var("signal"),state=const(None),measurement=const(None)),
            "body":call("effect",var("acc"),var("effect"))}),
    ],record(id=get(var("source"),"/id"),source=var("source"),signal=get(var("processed"),"/signal"),originalSignal=var("signal"),
        latent=var("latent"),tokens=var("tokens"),effects=var("effects"),processingState=get(var("processed"),"/state"),
        processingMeasurement=get(var("processed"),"/measurement"))))
    factor=math.sqrt(2) if plan["channels"]==2 else 1
    left=arithmetic("mul",const(factor),arithmetic("cos",arithmetic("mul",arithmetic("add",get(var("source"),"/pan"),const(1)),const(math.pi/4))))
    right=arithmetic("mul",const(factor),arithmetic("sin",arithmetic("mul",arithmetic("add",get(var("source"),"/pan"),const(1)),const(math.pi/4))))
    matrix=array(array(left,const(0)),array(const(0),right)) if plan["channels"]==2 else array(array(left),array(right))
    functions["mix_source"]=function(["stem"],bind([("source",get(var("stem"),"/source"))],record(
        id=get(var("stem"),"/id"),signal=get(var("stem"),"/signal"),startSample=const(0),gain=get(var("source"),"/gain"),matrix=matrix)))
    inputs={"op":"input","path":""}
    values=[
        ("encoded",get(native_invocation(namespace,entries["context"],record(text=get(inputs,"/instruction"))),"/result")),
        ("decoded",get(native_invocation(namespace,entries["structure"],record(context_tensor=get(var("encoded"),"/context"),context_mask=get(var("encoded"),"/mask"))),"/result")),
        ("selected",call("choose",var("decoded"),get(inputs,"/seed"),get(inputs,"/deterministic",False))),
        ("score",call("score_clock",get(var("selected"),"/value"))),
        ("stems",map_(get(var("score"),"/sources"),"source",call("render_source",var("source"),var("score"),get(var("encoded"),"/context"),get(var("encoded"),"/mask"),get(inputs,"/seed"),get(inputs,"/processing",{})))),
        ("mix",get(native_invocation(namespace,entries["mix"],record(stems=map_(var("stems"),"stem",call("mix_source",var("stem"))),
            samples=const(plan["samples"]),sampleRate=const(plan["sample_rate"]),channels=const(2))),"/result")),
        ("master",get(native_invocation(namespace,entries["master"],record(signal=get(var("mix"),"/signal"),sampleRate=const(plan["sample_rate"]),ceiling=const(plan["master_ceiling"]),
            references=map_(var("stems"),"stem",get(var("stem"),"/signal")))),"/result")),
        ("encoded_output",get(native_invocation(namespace,entries["export"],record(media=get(var("master"),"/signal"))),"/result")),
        ("stem_records",map_(var("stems"),"stem",bind([
            ("gained",get(native_invocation(namespace,entries["gain"],record(signal=get(var("stem"),"/signal"),sampleRate=const(plan["sample_rate"]),gain=get(var("master"),"/measurement/masterGain"))),"/result/signal")),
            ("encoded_stem",get(native_invocation(namespace,entries["export"],record(media=var("gained"))),"/result")),
            ("object",call("identity",const(namespace),get(inputs,"/seed"),record(operation=const(plan["operation"]),revision=get(inputs,"/revision"),source=get(var("stem"),"/id"),role=const("stem")))),
            ("resource",call("identity",const(namespace),get(inputs,"/seed"),record(operation=const(plan["operation"]),revision=get(inputs,"/revision"),source=get(var("stem"),"/id"),role=const("stem-resource")))),
        ],record(object=var("object"),resource=var("resource"),stem=merge(var("stem"),record(encoded=var("encoded_stem"),exportGain=get(var("master"),"/measurement/masterGain"))))))),
    ]
    retained=record(score=var("score"),scoreTokens=get(var("selected"),"/tokens"),stems=var("stems"),mix=get(var("mix"),"/signal"),
        audio=get(var("master"),"/signal"),mastering=get(var("master"),"/measurement"),seed=get(inputs,"/seed"),ownedOperations=const(entries),empiricalAcceptance=const("pending"))
    output=native_result("E05",namespace,plan,payload=record(sampleRate=const(plan["sample_rate"]),samples=const(plan["samples"]),
        score=var("score"),stems=map_(var("stem_records"),"row",record(object=get(var("row"),"/object"),id=get(var("row"),"/stem/id")))),
        construction=retained,encoded=var("encoded_output"),format_="wav",medium="media:audio")
    body=bind(values,bind([("result",output)],merge(var("result"),record(
        artifacts=concat(get(var("result"),"/artifacts"),map_(var("stem_records"),"row",record(id=get(var("row"),"/resource"),
            bytes=get(var("row"),"/stem/encoded/bytes"),mime=get(var("row"),"/stem/encoded/mime"),sha256=get(var("row"),"/stem/encoded/sha256"),
            filename=concat(const("Asterion-stem-"),get(var("row"),"/stem/id"),const(".wav")),construction=get(var("result"),"/construction")))),
        objects=concat(get(var("result"),"/objects"),map_(var("stem_records"),"row",record(id=get(var("row"),"/object"),kind=const("Object"),type=const("media:audio"),
            payload=record(title=get(var("row"),"/stem/id"),resource=get(var("row"),"/resource"),mime=const("audio/wav"),sampleRate=const(plan["sample_rate"]),
                construction=get(var("result"),"/construction"),exports=array(record(format=const("wav"),resource=get(var("row"),"/resource"),filename=const("Asterion-stem.wav")))))))))))
    return {"schema":"asterion.program/1","numericPolicy":"strict-reference-v1","functions":functions,"body":body}
