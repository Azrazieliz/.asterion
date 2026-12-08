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
    return {
        "sound.remix-source":function(["handle","revision"],bind([
            ("scoped",require(both(compare("eq",get(handle,"/namespace"),const(namespace)),
                compare("eq",get(handle,"/revision"),var("revision"))),const(True),"exact-local-E05-correction-source")),
            ("rows",lookup(get(handle,"/object"))),
            ("selected",selected("one-exact-retained-E05-stem")),
            ("stem",require(both(compare("eq",get(var("selected"),"/type"),const("media:audio")),
                compare("eq",get(var("selected"),"/payload/sampleRate"),const(plan["sample_rate"])),
                compare("ne",get(var("selected"),"/payload/sourceRole",None),const(None))),
                get(var("selected"),"/payload"),"select-an-isolated-stem-from-the-produced-sound")),
            ("rows",lookup(get(stem,"/construction"))),
            ("construction",selected("one-exact-retained-E05-construction")),
        ],require(both(compare("eq",get(var("construction"),"/type"),const("owned:E05-construction")),
            compare("eq",get(var("construction"),"/payload/schema"),const("asterion.retained-e05-stems/1"))),
            record(body=get(var("construction"),"/payload"),sourceRole=get(stem,"/sourceRole"),construction=get(stem,"/construction")),
            "retained-independent-pre-master-E05-sources-only"))),
        "sound.adjust-stems":function(["source","factor"],bind([
            ("stems",get(var("source"),"/body/stems")),
            ("role",get(var("source"),"/sourceRole")),
            ("one",require(compare("eq",length(filter_(var("stems"),"stem",compare("eq",get(stem,"/id"),var("role")))),
                const(1)),const(True),"exactly-one-retained-stem-role")),
            ("factor",require(both(compare("ge",var("factor"),const(0.)),compare("le",var("factor"),const(4.))),
                var("factor"),"finite-E05-stem-level-range")),
        ],map_(var("stems"),"stem",branch(compare("eq",get(stem,"/id"),var("role")),adjusted,stem)))),
    }


def bindings(inputs):
    original=get(var("prior"),"/body")
    return [
        ("prior",call("sound.remix-source",get(inputs,"/mixSource"),get(inputs,"/revision"))),
        ("sound_mode",call("sound.mode",get(original,"/soundMode",None))),
        ("voice_provider",get(original,"/voiceProvider",None)),
        ("native_score",get(original,"/nativeScore",None)),
        ("score",call("score_clock",get(original,"/score"))),
        ("selected",record(tokens=get(original,"/scoreTokens",None))),
        ("construction_context",record(retained=get(original,"/nativeConditioning",None))),
        ("stems",call("sound.adjust-stems",var("prior"),get(inputs,"/stemLevel"))),
        ("mix_edit",record(source=get(inputs,"/mixSource"),originalConstruction=get(var("prior"),"/construction"),
            sourceRole=get(var("prior"),"/sourceRole"),levelMultiplier=get(inputs,"/stemLevel"),
            retainedPreMasterSources=const(True),mode=const("one-stem-bus-level"))),
    ]
