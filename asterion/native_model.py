"""Optional numerical backends consume the native SDK's pinned model contract."""
import hashlib
import json
import math
import subprocess
from pathlib import Path

class NativeModel:
    def __init__(self,runtime,package,*,edit=False,dependencies=()):
        args=[str(runtime),"rpc",str(package)]
        if edit:args.append("--edit")
        args.extend(map(str,dependencies))
        self.proc=subprocess.Popen(args,stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,encoding="utf-8")
        try:self.initial=self.ask("inspect")
        except BaseException:self.close();raise
    def ask(self,method,**fields):
        raw=json.dumps({"method":method,**fields},ensure_ascii=False,allow_nan=False,separators=(",",":"))
        if len(raw.encode())>4*1024*1024:raise ValueError("native RPC request too large")
        self.proc.stdin.write(raw+"\n");self.proc.stdin.flush()
        line=self.proc.stdout.readline()
        if not line:raise RuntimeError(f"Native model process closed: {self.proc.poll()}")
        reply=json.loads(line)
        if "error" in reply:raise ValueError(reply["error"])
        return reply["ok"]
    def close(self):
        try:
            if self.proc.stdin and not self.proc.stdin.closed:self.proc.stdin.close()
            self.proc.wait(timeout=10)
        except subprocess.TimeoutExpired:self.proc.kill();self.proc.wait()
        finally:
            if self.proc.stdout:self.proc.stdout.close()
    def __enter__(self):return self
    def __exit__(self,*exc):self.close()

def array_for_tensor(rpc,descriptor):
    import numpy as np
    total=descriptor["byteLength"]
    if total>64*1024*1024:raise ValueError("bounded reference graph tensor")
    raw=bytearray()
    for start in range(0,total,65536):
        end=min(total,start+65536)
        result=rpc.ask("tensorRead",address=descriptor["address"],start=start,end=end)
        if result["tensor"]["sha256"]!=descriptor["sha256"] or result["tensor"]["revision"]!=descriptor["revision"]:raise ValueError("tensor pin changed")
        raw.extend(bytes.fromhex(result["bytes"]))
    if len(raw)!=total or hashlib.sha256(raw).hexdigest()!=descriptor["sha256"]:raise ValueError("tensor span digest")
    dtype=descriptor["dtype"];n=math.prod(descriptor["shape"])
    if n>4_000_000:raise ValueError("bounded reference graph tensor")
    if dtype=="f32le":values=np.frombuffer(raw,dtype="<f4").astype(np.float32)
    elif dtype=="f16le":values=np.frombuffer(raw,dtype="<f2").astype(np.float32)
    elif dtype=="bf16le":values=(np.frombuffer(raw,dtype="<u2").astype(np.uint32)<<16).view(np.float32)
    elif dtype in ("i8","u8","i4","u4"):
        if dtype.endswith("4"):
            packed=np.frombuffer(raw,dtype=np.uint8);values=np.empty(packed.size*2,dtype=np.int16)
            values[0::2]=packed&15;values[1::2]=packed>>4;values=values[:n]
            if dtype=="i4":values=np.where(values>=8,values-16,values)
        else:values=np.frombuffer(raw,dtype=np.int8 if dtype=="i8" else np.uint8)
        q=descriptor["quantization"]
        if q["scheme"]!="affine-per-tensor":raise ValueError("unsupported quantization")
        values=((values.astype(np.float64)-q["zeroPoint"])*(q["numerator"]/q["denominator"])).astype(np.float32)
    else:raise ValueError("unsupported tensor encoding")
    if values.size!=n or not np.isfinite(values).all():raise ValueError("invalid tensor extent or values")
    return values.astype(np.float32,copy=False).reshape(descriptor["shape"]).copy(order="C")

def validate_conditioning(graph,conditioning):
    import numpy as np
    if set(conditioning)!=set(graph["inputs"]):raise ValueError("conditioning names")
    out={}
    for k,p in graph["inputs"].items():
        v=conditioning[k]
        if any(v.get(field)!=p[field] for field in ("interface","shape","dtype")):raise ValueError("conditioning interface")
        values=np.asarray(v["values"],dtype=np.float32)
        if values.size!=math.prod(p["shape"]) or not np.isfinite(values).all():raise ValueError("conditioning extent or values")
        out[k]=values.reshape(p["shape"])
    return out

def load_json(path):
    def pairs(xs):
        result={}
        for k,v in xs:
            if k in result:raise ValueError("duplicate JSON key")
            result[k]=v
        return result
    return json.loads(Path(path).read_text(encoding="utf-8"),object_pairs_hook=pairs,parse_constant=lambda x: (_ for _ in ()).throw(ValueError(x)))
