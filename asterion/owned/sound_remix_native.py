"""Level correction from an exact retained pre-master E05 stem.

The selected stem identifies both the source construction and the one
editable source role. No proposed score, portable clip, or old mixed
waveform can stand in for the retained independent source states.
"""
from .resolver_native import const,var,record,get,at,bind,branch,call,compare,map_,merge,require,function
from .production_native import arithmetic,length,scoped_request
from .identification_native import filter_


def both(*items):
    return {"op":"and","items":list(items)}


def functions(namespace,plan):
    handle=var("handle")
    stem=var("stem")
    def selected(identity):
        return at(require(compare("eq",length(var("rows")),const(1)),var("rows"),identity),const(0))
    def lookup(identity):
        return get({"op":"native.query","request":scoped_request(handle,operation=const("get"),kind=const("objects"),
            id=identity,limit=const(1))},"/records")
    gain=map_(get(stem,"/source/gain"),"point",
        merge(var("point"),record(gain=arithmetic("mul",get(var("point"),"/gain"),var("factor")))))
    adjusted=merge(stem,record(source=merge(get(stem,"/source"),record(gain=gain))))
    score=var("score");selector=var("identity");event=var("event");old=var("target")
    events=get(score,"/events")
    matches=compare("eq",get(event,"/id"),selector)
    chosen=filter_(events,"event",matches)
    revised=arithmetic("mul",get(old,"/amplitude"),var("factor"))
    return {
        "sound.remix-source":function(["handle","revision","allowMix"],bind([
            ("scoped",require(both(compare("eq",get(handle,"/namespace"),const(namespace)),
                compare("eq",get(handle,"/revision"),var("revision"))),const(True),"exact-local-E05-correction-source")),
            ("rows",lookup(get(handle,"/object"))),
            ("selected",selected("one-exact-retained-E05-stem")),
            ("stem",require(both(compare("eq",get(var("selected"),"/type"),const("media:audio")),
                compare("eq",get(var("selected"),"/payload/sampleRate"),const(plan["sample_rate"])),
                {"op":"or","items":[var("allowMix"),compare("ne",get(var("selected"),"/payload/sourceRole",None),const(None))]}),
                get(var("selected"),"/payload"),"select-an-actual-retained-Sound-output")),
            ("rows",lookup(get(stem,"/construction"))),
            ("construction",selected("one-exact-retained-E05-construction")),
        ],require(both(compare("eq",get(var("construction"),"/type"),const("owned:E05-construction")),
            compare("eq",get(var("construction"),"/payload/schema"),const("asterion.retained-e05-stems/1"))),
            record(body=get(var("construction"),"/payload"),sourceRole=get(stem,"/sourceRole",None),construction=get(stem,"/construction")),
            "retained-independent-pre-master-E05-sources-only"))),
        "sound.adjust-stems":function(["source","factor"],bind([
            ("stems",get(var("source"),"/body/stems")),
            ("role",get(var("source"),"/sourceRole")),
            ("one",require(compare("eq",length(filter_(var("stems"),"stem",compare("eq",get(stem,"/id"),var("role")))),
                const(1)),const(True),"exactly-one-retained-stem-role")),
            ("factor",require(both(compare("ge",var("factor"),const(0.)),compare("le",var("factor"),const(4.))),
                var("factor"),"finite-E05-stem-level-range")),
        ],map_(var("stems"),"stem",branch(compare("eq",get(stem,"/id"),var("role")),adjusted,stem)))),
        "sound.adjust-event":function(["score","identity","factor"],bind([
            ("target",at(require(compare("eq",length(chosen),const(1)),chosen,"one-exact-retained-E05-score-event"),const(0))),
            ("authority",require(both(compare("ne",get(old,"/kind"),const("rest")),
                compare("eq",get(old,"/nativeArtistEvent",None),const(None)),
                {"op":"not","value":compare("in",selector,get(score,"/protectedArtistEventIds",[]))}),
                const(True),"cannot-overwrite-protected-Artist-material-or-a-rest")),
            ("factor",require(both(compare("ge",var("factor"),const(0.)),compare("le",var("factor"),const(4.))),
                var("factor"),"bounded-E05-event-amplitude-multiplier")),
        ],record(original=old,correctedAmplitude=revised,score=merge(score,record(
            events=map_(events,"event",branch(matches,merge(event,record(amplitude=revised)),event))))))),
    }


def bindings(inputs):
    original=get(var("prior"),"/body")
    return [
        ("prior",call("sound.remix-source",get(inputs,"/mixSource"),get(inputs,"/revision"),const(False))),
        ("sound_mode",call("sound.mode",get(original,"/soundMode",None))),
        ("voice_provider",get(original,"/voiceProvider",None)),
        ("native_score",get(original,"/nativeScore",None)),
        ("score",call("score_clock",get(original,"/score"))),
        ("selected",record(tokens=get(original,"/scoreTokens",None))),
        ("construction_context",record(retained=get(original,"/nativeConditioning",None))),
        ("render_scope",get(original,"/renderScope",None)),
        ("stems",call("sound.adjust-stems",var("prior"),get(inputs,"/stemLevel"))),
        ("mix_edit",record(source=get(inputs,"/mixSource"),originalConstruction=get(var("prior"),"/construction"),
            sourceRole=get(var("prior"),"/sourceRole"),levelMultiplier=get(inputs,"/stemLevel"),
            retainedPreMasterSources=const(True),mode=const("one-stem-bus-level"))),
    ]


def event_bindings(inputs):
    original=get(var("prior"),"/body")
    score=get(original,"/score")
    selector=get(inputs,"/eventId")
    old=get(var("event_repair"),"/original")
    target=get(old,"/source")
    scope=var("render_scope")
    stem=var("stem")
    synth=call("render_source",get(stem,"/source"),var("score"),
        get(scope,"/context"),get(scope,"/mask"),get(scope,"/seed"),get(scope,"/processing"),
        var("native_score"),get(scope,"/sourceBindings"),branch(compare("eq",get(scope,"/reference/sourceRole",None),target),
            get(scope,"/reference"),const(None)))
    return [
        ("prior",call("sound.remix-source",get(inputs,"/mixSource"),get(inputs,"/revision"),const(True))),
        ("sound_mode",call("sound.mode",get(original,"/soundMode",None))),
        ("voice_provider",get(original,"/voiceProvider",None)),
        ("originalNative",get(original,"/nativeScore",None)),
        ("event_repair",call("sound.adjust-event",score,selector,get(inputs,"/eventLevel"))),
        ("score",call("score_clock",get(var("event_repair"),"/score"))),
        ("native_score",branch(compare("eq",var("originalNative"),const(None)),const(None),merge(var("originalNative"),record(score=var("score"))))),
        ("selected",record(tokens=const(None))),
        ("construction_context",record(retained=get(original,"/nativeConditioning",None))),
        ("render_scope",require(compare("ne",get(original,"/renderScope",None),const(None)),get(original,"/renderScope"),
            "exact-retained-source-computational-context-required")),
        ("stems",get(original,"/stems")),
        ("unique_role",require(compare("eq",length(filter_(var("stems"),"stem",compare("eq",get(stem,"/id"),target))),
            const(1)),const(True),"exactly-one-affected-E05-source-role")),
        ("stems",map_(var("stems"),"stem",branch(compare("eq",get(stem,"/id"),target),synth,stem))),
        ("mix_edit",record(source=get(inputs,"/mixSource"),originalConstruction=get(var("prior"),"/construction"),event=selector,
            sourceRole=target,originalAmplitude=get(old,"/amplitude"),correctedAmplitude=get(var("event_repair"),"/correctedAmplitude"),
            independentlyRetainedOtherSources=const(True),mode=const("one-score-event-amplitude"))),
    ]
