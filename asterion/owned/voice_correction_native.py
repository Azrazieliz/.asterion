"""Re-export a selected E06 take after one bounded native pitch correction."""
from math import isfinite

from .contracts import OwnedFault
from .resolver_native import const,var,record,get,bind,at,call,compare,require
from .production_native import length,native_invocation,native_result,scoped_request,uuid_functions


def correction_policy(value,calibration,maximum_samples):
    keys={"maximumEditSamples","edgeFadeSamples","maximumCorrectionCents","maximumErrorCents","maximumSourceDriftCents"}
    if (not isinstance(value,dict) or set(value)!=keys or
            any(type(value[k]) is not int or not 1<=value[k]<=maximum_samples for k in ("maximumEditSamples","edgeFadeSamples")) or
            any(type(value[k]) not in (int,float) or not isfinite(value[k]) or value[k]<=0 for k in keys-{"maximumEditSamples","edgeFadeSamples"})):
        raise OwnedFault("invalid_profile","Voice pitch repair needs exact admitted sample, fade and cents limits")
    if value["maximumEditSamples"]<=2*value["edgeFadeSamples"] or value["maximumCorrectionCents"]>900:
        raise OwnedFault("invalid_profile","Local voiced phase correction exceeds its supported overlap domain")
    observed=("analysisChannel","minimumFrequencyHz","maximumFrequencyHz","minimumRms","maximumNormalizedTrough","calibration")
    return {**value,**{key:calibration[key] for key in observed}}


def correction_program(namespace,plan,operations):
    entries={key:operations[name] for key,name in plan["entries"].items()}
    inputs={"op":"input","path":""}
    handle=var("handle")
    def both(*items):return {"op":"and","items":list(items)}
    def load(identity):
        return get({"op":"native.query","request":scoped_request(handle,operation=const("get"),kind=const("objects"),
            id=identity,limit=const(1))},"/records")
    def single(identity,reason):
        return bind([("rows",load(identity))],at(require(compare("eq",length(var("rows")),const(1)),var("rows"),reason),const(0)))
    args=record(signal=get(var("prior"),"/realization/signal"),sampleRate=const(plan["sample_rate"]),
        startSample=get(inputs,"/startSample"),endSample=get(inputs,"/endSample"),targetHz=get(inputs,"/targetHz"))
    body=bind([
        ("handle",require(both(compare("eq",get(inputs,"/voiceSource/namespace"),const(namespace)),
            compare("eq",get(inputs,"/voiceSource/revision"),get(inputs,"/revision"))),get(inputs,"/voiceSource"),"local-pinned-voice-correction-only")),
        ("audio",single(get(handle,"/object"),"exact-retained-vocal-take")),
        ("reference",require(both(compare("eq",get(var("audio"),"/type"),const("media:audio")),
            compare("eq",get(var("audio"),"/payload/sampleRate"),const(plan["sample_rate"])),
            compare("ne",get(var("audio"),"/payload/performance",None),const(None))),
            get(var("audio"),"/payload"),"select-an-actual-vocal-take-not-music-or-a-study")),
        ("source",single(get(var("reference"),"/construction"),"exact-retained-vocal-construction")),
        ("prior",require(compare("eq",get(var("source"),"/type"),const("owned:E06-construction")),
            get(var("source"),"/payload"),"actual-E06-operational-voice-state")),
        ("repair",get(native_invocation(namespace,entries["pitch_correct"],args),"/result")),
        ("wav",get(native_invocation(namespace,entries["export"],record(media=get(var("repair"),"/signal"))),"/result")),
        ("flac",get(native_invocation(namespace,entries["export_flac"],record(media=get(var("repair"),"/signal"))),"/result")),
        ("pitchRepair",record(source=handle,priorConstruction=get(var("reference"),"/construction"),
            correction=get(var("repair"),"/measurement"),scorePitchAuthorityRetained=const(True))),
    ],native_result("E06",namespace,plan,payload=record(sampleRate=const(plan["sample_rate"]),samples=get(var("repair"),"/clock/samples"),
        transcript=get(var("reference"),"/transcript"),pronunciation=get(var("reference"),"/pronunciation"),
        pronunciationAuthority=get(var("reference"),"/pronunciationAuthority",None),
        score=get(var("reference"),"/score"),performance=get(var("reference"),"/performance"),identity=get(var("reference"),"/identity",None),
        pitchRepair=var("pitchRepair")),construction=record(transcript=get(var("prior"),"/transcript"),
            pronunciation=get(var("prior"),"/pronunciation"),pronunciationAuthority=get(var("prior"),"/pronunciationAuthority",None),
            score=get(var("prior"),"/score"),performance=get(var("prior"),"/performance"),
            timeline=get(var("prior"),"/timeline"),realization=record(signal=get(var("repair"),"/signal"),source=get(var("reference"),"/identity",None)),
            pitchRepair=var("pitchRepair"),empiricalAcceptance=const("pending")),
        encoded=var("wav"),format_="wav",medium="media:audio",alternate_exports=(("flac",var("flac")),)))
    return {"schema":"asterion.program/1","numericPolicy":"strict-reference-v1","functions":uuid_functions(),"body":body}
