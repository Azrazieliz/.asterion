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
    ],require({"op":"and","items":[compare("gt",var("form_end"),zero),compare("le",var("form_end"),rational(end))]},var("score"),"complete-source-form-within-admitted-clock")))
    functions["score_samples"]=function(["score"],bind([
        ("end",{"op":"fold","value":get(var("score"),"/sections"),"itemName":"section","initial":zero,
            "body":time_add(get(var("section"),"/start"),get(var("section"),"/duration"))}),
        ("clock",{"op":"rational","value":var("end"),"scale":const(plan["sample_rate"])}),
    ],require(compare("eq",get(var("clock"),"/denominator"),const(1)),get(var("clock"),"/numerator"),"score-duration-on-exact-sample-clock")))
    functions["sound.crop"]=function(["signal","samples"],require({"op":"and","items":[compare("gt",var("samples"),const(0)),
        compare("le",var("samples"),get(var("signal"),"/shape/2"))]},
        record(shape=array(const(1),get(var("signal"),"/shape/1"),var("samples")),
            values={"op":"fold","value":{"op":"range","start":const(0),"end":get(var("signal"),"/shape/1")},"itemName":"channel","initial":const([]),
                "body":concat(var("acc"),map_({"op":"range","start":const(0),"end":var("samples")},"sample",
                    at(get(var("signal"),"/values"),integer("add",integer("mul",var("channel"),get(var("signal"),"/shape/2")),var("sample")))))}),
        "actual-sound-sample-extent"))
    return functions


def artist_functions(namespace,plan):
    """Compile an actual Artist tick/pitch authority into E05's native clock.

    The receiving model supplies source realization and any additional voices.
    It cannot rewrite the Artist's original notes, form, metre or tuning.
    """
    functions={}
    native=var("native");score=get(native,"/score");clock=get(native,"/clock");pitch=get(native,"/pitch")
    functions["artist.seconds"]=function(["ticks","clock"],{"op":"rational","value":var("ticks"),
        "scale":{"op":"rational","value":const(60),"scale":record(
            numerator=get(rational(get(var("clock"),"/tempoBeatsPerMinute")),"/denominator"),
            denominator=integer("mul",get(rational(get(var("clock"),"/tempoBeatsPerMinute")),"/numerator"),get(var("clock"),"/ticksPerBeat")))}})
    original_events=map_(get(score,"/events"),"event",record(
        id=call("identity",const(namespace),get(score,"/seed"),record(source=get(native,"/source"),event=var("event"),index=var("index"))),
        source=get(var("event"),"/role"),kind=const("note"),
        start=call("artist.seconds",get(var("event"),"/startTick"),clock),
        duration=call("artist.seconds",get(var("event"),"/durationTicks"),clock),
        frequency_hz=arithmetic("mul",get(pitch,"/referenceFrequencyHz"),arithmetic("exp",arithmetic("mul",const(math.log(2)),
            arithmetic("div",arithmetic("sub",get(var("event"),"/pitch"),get(pitch,"/referencePitch")),get(pitch,"/semitonesPerOctave"))))),
        amplitude=get(var("event"),"/velocity"),articulation=get(var("event"),"/articulation"),causes=const([]),
        harmonic_role=get(var("event"),"/role"),gesture=get(var("event"),"/articulation"),nativeArtistEvent=var("event")))
    sections=map_(get(score,"/sections"),"section",record(
        id=call("identity",const(namespace),get(score,"/seed"),record(source=get(native,"/source"),section=get(var("section"),"/index"))),
        start=call("artist.seconds",integer("mul",integer("mul",get(var("section"),"/startBar"),get(score,"/metre/beatsPerBar")),get(clock,"/ticksPerBeat")),clock),
        duration=call("artist.seconds",integer("mul",integer("mul",get(var("section"),"/bars"),get(score,"/metre/beatsPerBar")),get(clock,"/ticksPerBeat")),clock),
        purpose=get(var("section"),"/state"),meter_numerator=integer("mul",get(score,"/metre/beatsPerBar"),at(get(clock,"/beatUnit"),const(0))),meter_denominator=at(get(clock,"/beatUnit"),const(1)),
        tempo_bpm=get(clock,"/tempoBeatsPerMinute"),tonal_context=get(score,"/era"),motif_relations=const([]),nativeArtistSection=var("section")))
    functions["artist.realize-score"]=function(["native","proposal"],bind([
        ("clock_valid",require({"op":"and","items":[compare("gt",get(clock,"/tempoBeatsPerMinute"),const(0)),compare("gt",get(clock,"/ticksPerBeat"),const(0)),
            compare("eq",get(clock,"/ticksPerBeat"),get(score,"/ticksPerBeat")),compare("gt",at(get(clock,"/beatUnit"),const(0)),const(0)),compare("gt",at(get(clock,"/beatUnit"),const(1)),const(0)),
            compare("eq",get(clock,"/beatUnit"),get(score,"/metre/beatUnit")),
            compare("gt",get(pitch,"/referenceFrequencyHz"),const(0)),compare("gt",get(pitch,"/semitonesPerOctave"),const(0))]},const(True),"explicit-Artist-clock-and-tuning")),
        ("roles",{"op":"unique","value":map_(get(score,"/events"),"event",get(var("event"),"/role"))}),
        ("sources",get(var("proposal"),"/sources")),
        ("source_roles",map_(var("sources"),"source",get(var("source"),"/id"))),
        ("all_roles",require(all_(var("roles"),"role",compare("in",var("role"),var("source_roles"))),const(True),"Artist-native-role-needs-actual-owned-source-realization")),
        ("retained_events",original_events),
        ("other_events",filter_(get(var("proposal"),"/events"),"event",{"op":"not","value":compare("in",get(var("event"),"/source"),var("roles"))})),
    ],merge(var("proposal"),record(events=concat(var("retained_events"),var("other_events")),sections=sections,
        nativeArtistAuthority=native,protectedArtistEventIds=map_(var("retained_events"),"event",get(var("event"),"/id")),
        canonicalAuthorityChanged=const(False),receiverAdaptation=const(False)))))
    return functions


def sound_program(namespace,plan,operations):
    from .construction_native import native_functions, condition_bindings
    entries={key:operations[name] for key,name in plan["entries"].items()}
    required={"context","structure","score_tokens","structure_context","flow","codec","export","export_flac","mix","master","gain","filter","convolve","resample","impulse_decode"}
    if not required<=entries.keys():raise OwnedFault("incomplete_plan","Sound requires actual owned score, stem and analytic production closures")
    if plan["channels"] not in (1,2):
        raise OwnedFault("incompatible_plan","This stereo pan plan needs an explicit multichannel matrix profile for other source channel counts")
    functions={**uuid_functions(),**value_functions(),**resource_functions(),**structural_functions(plan),**artist_functions(namespace,plan),**native_functions(namespace,plan,entries)}
    functions["effect"]=function(["state","effect"],branch(compare("eq",get(var("effect"),"/operation"),const("biquad")),
        get(native_invocation(namespace,entries["filter"],record(signal=get(var("state"),"/signal"),sampleRate=const(plan["sample_rate"]),
            coefficients=get(var("effect"),"/coefficients"),state=get(var("effect"),"/state",[[0.]*plan["channels"],[0.]*plan["channels"]]))),"/result"),
        require(compare("eq",get(var("effect"),"/operation"),const("convolution")),bind([
            ("raw",call("read_resource",get(var("effect"),"/impulse"))),
            ("decoded",get(native_invocation(namespace,entries["impulse_decode"],record(bytes=get(var("raw"),"/bytes"),track=get(var("effect"),"/impulse/track",None))),"/result")),
            ("impulse",branch(compare("eq",get(var("decoded"),"/sampleRate"),const(plan["sample_rate"])),get(var("decoded"),"/audio"),
                get(native_invocation(namespace,entries["resample"],record(signal=get(var("decoded"),"/audio"),sourceRate=get(var("decoded"),"/sampleRate"),sampleRate=const(plan["sample_rate"]))),"/result/signal"))),
        ],get(native_invocation(namespace,entries["convolve"],record(signal=get(var("state"),"/signal"),impulse=var("impulse"),sampleRate=const(plan["sample_rate"]))),"/result")),"admitted-native-signal-effect")))
    functions["render_source"]=function(["source","score","context","mask","seed","processing"],bind([
        ("tokens",get(native_invocation(namespace,entries["score_tokens"],record(captured=record(score=var("score"),source=get(var("source"),"/id")))),"/result/tokens")),
        ("condition",get(native_invocation(namespace,entries["structure_context"],record(tokens=var("tokens"),native=var("context"),native_mask=var("mask"))),"/result/outputs")),
        ("initial",{"op":"random","seed":record(seed=var("seed"),source=get(var("source"),"/id")),"stream":"owned-sound-source","shape":const(plan["latent_shape"]),"distribution":"normal"}),
        ("latent",get(native_invocation(namespace,entries["flow"],record(state=var("initial"),native=get(var("condition"),"/context"),native_mask=get(var("condition"),"/mask"),time=const({"shape":[1],"values":[0]}))),"/result/outputs/state")),
        ("signal",call("sound.crop",get(native_invocation(namespace,entries["codec"],record(latent=var("latent"))),"/result/outputs/media"),call("score_samples",var("score")))),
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
        *condition_bindings(record(nativeConstruction=get(inputs,"/nativeScore",None))),
        ("native_score",get(inputs,"/nativeScore",None)),
        ("artist_score",branch(compare("eq",var("native_score"),const(None)),const(False),compare("in",const("ticksPerBeat"),keys(get(var("native_score"),"/score"))))),
        ("decoded",branch({"op":"or","items":[compare("eq",var("native_score"),const(None)),var("artist_score")]},
            get(native_invocation(namespace,entries["structure"],record(context_tensor=get(var("encoded"),"/context"),context_mask=get(var("encoded"),"/mask"))),"/result"),const(None))),
        ("selected",branch({"op":"or","items":[compare("eq",var("native_score"),const(None)),var("artist_score")]},
            call("choose",var("decoded"),get(inputs,"/seed"),get(inputs,"/deterministic",False)),
            record(value=get(var("native_score"),"/score"),tokens=const(None),origin=const("direct-independent-native-score")))),
        ("score",call("score_clock",branch(var("artist_score"),call("artist.realize-score",var("native_score"),get(var("selected"),"/value")),get(var("selected"),"/value")))),
        ("stems",map_(get(var("score"),"/sources"),"source",call("render_source",var("source"),var("score"),get(var("encoded"),"/context"),get(var("encoded"),"/mask"),get(inputs,"/seed"),get(inputs,"/processing",{})))),
        ("output_samples",{"op":"fold","value":var("stems"),"itemName":"stem","initial":call("score_samples",var("score")),
            "body":branch(compare("gt",get(var("stem"),"/signal/shape/2"),var("acc")),get(var("stem"),"/signal/shape/2"),var("acc"))}),
        ("output_samples",require(compare("le",var("output_samples"),const(plan["maximum_output_samples"])),var("output_samples"),"complete-acoustic-tail-resource-admission")),
        ("mix",get(native_invocation(namespace,entries["mix"],record(stems=map_(var("stems"),"stem",call("mix_source",var("stem"))),
            samples=var("output_samples"),sampleRate=const(plan["sample_rate"]),channels=const(2))),"/result")),
        ("master",get(native_invocation(namespace,entries["master"],record(signal=get(var("mix"),"/signal"),sampleRate=const(plan["sample_rate"]),ceiling=const(plan["master_ceiling"]),
            references=map_(var("stems"),"stem",get(var("stem"),"/signal")))),"/result")),
        ("encoded_output",get(native_invocation(namespace,entries["export"],record(media=get(var("master"),"/signal"))),"/result")),
        ("encoded_flac",get(native_invocation(namespace,entries["export_flac"],record(media=get(var("master"),"/signal"))),"/result")),
        ("stem_records",map_(var("stems"),"stem",bind([
            ("gained",get(native_invocation(namespace,entries["gain"],record(signal=get(var("stem"),"/signal"),sampleRate=const(plan["sample_rate"]),gain=get(var("master"),"/measurement/masterGain"))),"/result/signal")),
            ("encoded_stem",get(native_invocation(namespace,entries["export"],record(media=var("gained"))),"/result")),
            ("object",call("identity",const(namespace),get(inputs,"/seed"),record(operation=const(plan["operation"]),revision=get(inputs,"/revision"),input=inputs,source=get(var("stem"),"/id"),role=const("stem")))),
            ("resource",call("identity",const(namespace),get(inputs,"/seed"),record(operation=const(plan["operation"]),revision=get(inputs,"/revision"),input=inputs,source=get(var("stem"),"/id"),role=const("stem-resource")))),
        ],record(object=var("object"),resource=var("resource"),stem=merge(var("stem"),record(encoded=var("encoded_stem"),exportGain=get(var("master"),"/measurement/masterGain"))))))),
    ]
    retained=record(score=var("score"),scoreTokens=get(var("selected"),"/tokens"),stems=var("stems"),mix=get(var("mix"),"/signal"),
        audio=get(var("master"),"/signal"),nativeScore=get(inputs,"/nativeScore",None),nativeConditioning=get(var("construction_context"),"/retained"),
        mastering=get(var("master"),"/measurement"),seed=get(inputs,"/seed"),ownedOperations=const(entries),empiricalAcceptance=const("pending"))
    output=native_result("E05",namespace,plan,payload=record(sampleRate=const(plan["sample_rate"]),samples=var("output_samples"),
        score=var("score"),stems=map_(var("stem_records"),"row",record(object=get(var("row"),"/object"),id=get(var("row"),"/stem/id")))),
        construction=retained,encoded=var("encoded_output"),format_="wav",medium="media:audio",alternate_exports=(("flac",var("encoded_flac")),))
    body=bind(values,bind([("result",output)],merge(var("result"),record(
        artifacts=concat(get(var("result"),"/artifacts"),map_(var("stem_records"),"row",record(id=get(var("row"),"/resource"),
            bytes=get(var("row"),"/stem/encoded/bytes"),mime=get(var("row"),"/stem/encoded/mime"),sha256=get(var("row"),"/stem/encoded/sha256"),
            filename=concat(const("Asterion-stem-"),get(var("row"),"/stem/id"),const(".wav")),construction=get(var("result"),"/construction")))),
        objects=concat(get(var("result"),"/objects"),map_(var("stem_records"),"row",record(id=get(var("row"),"/object"),kind=const("Object"),type=const("media:audio"),
            payload=record(title=get(var("row"),"/stem/id"),resource=get(var("row"),"/resource"),mime=const("audio/wav"),sampleRate=const(plan["sample_rate"]),
                construction=get(var("result"),"/construction"),exports=array(record(format=const("wav"),resource=get(var("row"),"/resource"),filename=const("Asterion-stem.wav")))))))))))
    return {"schema":"asterion.program/1","numericPolicy":"strict-reference-v1","functions":functions,"body":body}
