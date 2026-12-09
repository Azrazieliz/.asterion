"""Short Sound production conditioned on actual authorized original audio."""
from .identification_native import filter_,keys
from .production_native import length,native_invocation,scoped_request
from .resolver_native import const,var,record,get,at,bind,branch,call,compare,map_,require,function


def both(*items):return {"op":"and","items":list(items)}


def reference_functions(namespace,plan,entries):
    source=var("handle")
    def invoke(key,**values):return get(native_invocation(namespace,entries[key],record(**values)),"/result")
    def source_roles(score):return map_(get(score,"/sources"),"source",get(var("source"),"/id"))
    role=var("requestedRole")
    available=source_roles(var("score"))
    return {
        "sound.reference-admissible":function(["score","hasReference","requestedRole"],
            branch(var("hasReference"),branch(compare("eq",role,const(None)),
                compare("eq",length(available),const(1)),compare("in",role,available)),const(True))),
        "sound.reference-latent":function(["handle","score","requestedRole","bindings","window"],bind([
            ("admitted",require(call("sound.reference-admissible",var("score"),const(True),role),const(True),
                "select-the-exact-sound-source-role-to-condition")),
            ("role",branch(compare("eq",role,const(None)),at(available,const(0)),role)),
            ("local",require({"op":"not","value":compare("in",var("role"),keys(var("bindings")))},const(True),
                "reference-condition-an-owned-Sound-role-not-a-clipped-producer")),
            ("meta",get({"op":"native.query","request":scoped_request(source,operation=const("resourceInfo"),
                id=get(source,"/object"))},"/info")),
            ("preflight",require(both(compare("gt",get(var("meta"),"/size"),const(0)),
                compare("le",get(var("meta"),"/size"),const(plan["maximum_source_bytes"]))),const(True),
                "bounded-original-sound-reference")),
            ("raw",get(call("read_resource_bounded",source,const(plan["maximum_source_bytes"])),"/bytes")),
            ("hash",require(compare("eq",{"op":"bytes.sha256","bytes":var("raw")},get(var("meta"),"/sha256")),
                get(var("meta"),"/sha256"),"verified-original-sound-reference-bytes")),
            ("audio",invoke("impulse_decode",bytes=var("raw"),track=get(source,"/track",None))),
            ("audio",require(compare("eq",get(var("audio"),"/sourceSha256"),var("hash")),var("audio"),"decoder-consumed-the-exact-original-sound")),
            ("padded",invoke("reference_window",signal=get(var("audio"),"/audio"),sampleRate=get(var("audio"),"/sampleRate"),
                window=var("window"))),
            ("resampled",branch(compare("eq",get(var("audio"),"/sampleRate"),const(plan["sample_rate"])),get(var("padded"),"/signal"),
                get(invoke("resample",signal=get(var("padded"),"/signal"),sourceRate=get(var("audio"),"/sampleRate"),
                    sampleRate=const(plan["sample_rate"])),"/signal"))),
            ("native",invoke("reference_pad",signal=var("resampled"),sampleRate=const(plan["sample_rate"]),window=const(None))),
            ("latent",get(invoke("source_codec",media=get(var("native"),"/signal")),"/outputs/latent")),
        ],record(owner=source,sourceRole=var("role"),sourceSha256=var("hash"),originalRate=get(var("audio"),"/sampleRate"),
            originalSelection=get(var("padded"),"/measurement"),codecSelection=get(var("native"),"/measurement"),sourceLatent=var("latent")))),
    }


def selected_references(inputs):
    """Caller handles stay exact; scope is selected before using any original."""
    sources=get(inputs,"/nativeInputs/source",[])
    return require(compare("le",length(sources),const(1)),sources,"one-explicit-original-Sound-reference-per-conditioned-role")
