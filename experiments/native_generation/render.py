#!/usr/bin/env python3
"""Generate from an independent native intelligence and appearance file.
Only Python standard library is used to marshal the noise and export native pixels.
Every learned operation is executed by asterion-store. No torch, numpy, images,
model download, external service, or acquisition program is needed.
"""
import argparse
import hashlib
import json
from pathlib import Path
import random
import struct
import subprocess
import time
import zlib

IFACE = 'asterion/experimental-image-v1'
BUDGET = {'workUnits': 900000000, 'liveValueBytes': 134217728}
def sha(p): return hashlib.sha256(Path(p).read_bytes()).hexdigest()
def need(ok,msg):
    if not ok: raise RuntimeError(msg)
class RPC:
    def __init__(self,rt,p,edit=False):
        self.proc=subprocess.Popen([str(rt),'rpc',str(p)]+(['--edit'] if edit else []),stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True)
    def ask(self,m,**kw):
        self.proc.stdin.write(json.dumps({'method':m,**kw},allow_nan=False,separators=(',',':'))+'\n'); self.proc.stdin.flush()
        line=self.proc.stdout.readline(); need(line,'native runtime closed')
        r=json.loads(line); need('error' not in r,str(r.get('error'))); return r['ok']
    def __enter__(self): return self
    def __exit__(self,*exc):
        self.proc.stdin.close(); self.proc.wait(timeout=30); self.proc.stdout.close()
def obj(id,typ,value): return dict(id=id,type=typ,refs=[],authority='fixed',value=value)
def author(r,**kw): return r.ask('author',expected=r.ask('inspect')['revision'],**kw)
def pin(rt,p):
    with RPC(rt,p) as r:
        need(r.ask('verify')['verified'],'native verification'); rev=r.ask('inspect')['revision']
    return dict(revision=rev,sha256=sha(p))
def read_tensor(r,address,dest):
    d=r.ask('tensorDescribe',address=address)
    need(d['dtype']=='f32le','unsupported output dtype')
    r.ask('tensorExport',address=address,expected=d['revision'],sha256=d['sha256'],maxBytes=d['byteLength'],path=str(dest))
    need(sha(dest)==d['sha256'],'native tensor digest mismatch')
    data=dest.read_bytes(); dest.unlink()
    return d,data
def png_bytes(shape,raw):
    import math
    need(len(shape)==4 and shape[:2]==[1,3],'native output must be NCHW RGB')
    h,w=shape[2:]; n=h*w
    need(0<n<=1048576 and len(raw)==12*n,'invalid raster extent')
    v=struct.unpack('<'+'f'*(3*n),raw)
    need(all(math.isfinite(x) for x in v),'nonfinite raster')
    rows=bytearray()
    for y in range(h):
        rows.append(0)
        for x in range(w):
            at=y*w+x
            for c in range(3): rows.append(round(min(255,max(0,(v[at+c*n]+1)*127.5))))
    def chunk(t,p): return struct.pack('>I',len(p))+t+p+struct.pack('>I',zlib.crc32(t+p)&0xffffffff)
    return b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',w,h,8,2,0,0,0))+chunk(b'IDAT',zlib.compress(rows,6))+chunk(b'IEND',b'')
def generate(rt,core,appearance,output,seed):
    rt,core,appearance,output=map(lambda p:Path(p).resolve(),(rt,core,appearance,output))
    name=output.stem; need(name.isalnum() and name[0].isalpha() and output.suffix=='.asterion','output name must be an alphanumeric Asterion identity')
    need(not output.exists() and not output.with_suffix('.png').exists(),'output already exists'); output.parent.mkdir(parents=True,exist_ok=True)
    cp,sp=pin(rt,core),pin(rt,appearance)
    # The exact graph and style slot map are resolved from native knowledge files.
    subprocess.run([str(rt),'new',str(output),name,'intelligence'],check=True,capture_output=True)
    style=appearance.stem
    plan=obj('Composition','knowledge:composition',dict(version=1,members={'core':{'contract':'ImageCore/Contract'},'appearance':{'contract':style+'/Contract'}},bindings={'topology':dict(member='core',facet='Topology',interface=IFACE+'/topology',type='core:data',delivery='value'),'appearance':dict(member='appearance',facet='Bindings',interface=IFACE+'/appearance',type='core:data',delivery='value')},execution=dict(kind='core',target='ImageCore/resolve')))
    import tempfile
    with tempfile.TemporaryDirectory(prefix='asterion-independent-') as td, RPC(rt,output,True) as r:
        td=Path(td)
        rev=author(r,embedded=[{'path':str(core),'revision':cp['revision'],'link':True},{'path':str(appearance),'revision':sp['revision'],'link':True}],objects=[plan])['revision']
        q=dict(address=name+'/Composition',expected=rev,inputs={},seed=seed)
        comp=r.ask('knowledgeCompose',**q); need(not comp['losses'] and comp['sourceAuthorityPreserved'],'knowledge lost')
        resolved=r.ask('knowledgeApply',**q,id='ResolvedKnowledge'); need(resolved['committed'],'native resolution not committed')
        graph,bindings=resolved['result']; need(not(set(bindings)&set(graph['parameters'])),'slot collision')
        known=set(graph['inputs'])|set(graph['parameters'])|{n['id'] for n in graph['nodes']}
        required={i for n in graph['nodes'] for i in n['inputs'] if i not in known}
        need(set(bindings)==required and all(v.startswith(style+'/') for v in bindings.values()),'style package must fill exactly the open graph slots')
        graph['parameters'].update(bindings); port=graph['inputs']['Noise']; need(port['dtype']=='f32le' and port['interface']==IFACE+'/noise' and port['shape'][0]==1 and len(port['shape'])==2,'invalid noise port')
        count=port['shape'][1]; need(0<count<=65536,'noise extent'); rng=random.Random(seed)
        noise=td/'noise.bin'; noise.write_bytes(struct.pack('<'+'f'*count,*(rng.gauss(0,1) for _ in range(count))))
        rev=author(r,resources=[{'name':'noise','path':str(noise)}],objects=[obj('Generator','model:graph',graph),obj('Noise','model:tensor',dict(version=1,resource='noise',shape=port['shape'],dtype='f32le',interface=port['interface'],sha256=sha(noise)))])['revision']
        desc=r.ask('modelGraph',address=name+'/Generator',executionBudget=BUDGET); need(desc['requestedBinaryExecution']['withinBudgets'],'native host budget exceeded')
        query=dict(address=name+'/Generator',conditioning={'Noise':{'tensor':name+'/Noise'}},executionBudget=BUDGET)
        t=time.monotonic(); g=r.ask('modelMaterialize',expected=rev,id='Generated',**query); elapsed=time.monotonic()-t; need(g['committed'],'native materialization failed')
        rgb,raw=read_tensor(r,name+'/Generated.Output.rgb',td/'rgb.bin'); content=r.ask('tensorDescribe',address=name+'/Generated.Output.content')
        png=output.with_suffix('.png'); png.write_bytes(png_bytes(rgb['shape'],raw))
        evidence=dict(seed=seed,coreRevision=cp['revision'],appearanceRevision=sp['revision'],noiseSha256=sha(noise),rgbSha256=rgb['sha256'],contentSha256=content['sha256'],pngSha256=sha(png),runtimeSha256=sha(rt),nativeMilliseconds=round(elapsed*1000),nativeGraphNodes=len(graph['nodes']))
        author(r,resources=[{'name':'artwork','path':str(png)}],objects=[obj('Artwork','media:image',{'mime':'image/png','resource':'artwork'}),obj('GenerationEvidence','core:data',evidence)])
        need(r.ask('knowledgeReplay',id='ResolvedKnowledge')['verified'],'native knowledge replay failed')
        replay=r.ask('modelMaterialize',expected=r.ask('inspect')['revision'],id='Replay',**query)
        need(replay['outputs']['rgb']['sha256']==rgb['sha256'] and replay['outputs']['content']['sha256']==content['sha256'],'native graph replay failed')
    need(pin(rt,core)==cp and pin(rt,appearance)==sp,'source packages changed')
    return dict(evidence=evidence,package=pin(rt,output),png=png.name,exactReplay=True)
if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for arg in ('runtime','core','appearance','output'): p.add_argument('--'+arg,type=Path,required=True)
    p.add_argument('--seed',type=int,required=True); a=p.parse_args()
    print(json.dumps(generate(a.runtime,a.core,a.appearance,a.output,a.seed),indent=2))
