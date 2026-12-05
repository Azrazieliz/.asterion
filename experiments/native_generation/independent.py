#!/usr/bin/env python3
"""Independent Asterion visual synthesis: local acquisition, native graph inference.
No external model, pretrained weights, source image at generation time, or API.
"""
import argparse, hashlib, json, subprocess, time
from pathlib import Path
import numpy as np
from PIL import Image, ImageOps
import torch
from torch import nn
import torch.nn.functional as F
Z=96
IFACE='asterion/experimental-image-v1'
BUDGET={'workUnits':900000000,'liveValueBytes':134217728}
def sha(p): return hashlib.sha256(Path(p).read_bytes()).hexdigest()
def digest(b): return hashlib.sha256(b).hexdigest()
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
def new(rt,p,name,profile): subprocess.run([str(rt),'new',str(p),name,profile],check=True,capture_output=True)
def obj(id,typ,value): return dict(id=id,type=typ,refs=[],authority='fixed',value=value)
def author(r,**kw): return r.ask('author',expected=r.ask('inspect')['revision'],**kw)
def pin(rt,p):
    with RPC(rt,p) as r:
        need(r.ask('verify')['verified'],'native verification'); rev=r.ask('inspect')['revision']
    return dict(path=p.name,revision=rev,sha256=sha(p))
def port(shape,interface): return dict(shape=list(shape),dtype='f32le',interface=interface)
class FieldDecoder(nn.Module):
    """Shared spatial construction; separately authored learned appearance operators.
    Each style owns full channel-mixing and spatial convolution at every scale.
    """
    def __init__(self,styles,size):
        super().__init__(); self.channels=[80,64,48,32,24,16,12][:int(np.log2(size))-1]
        self.seed=nn.Linear(Z,16*self.channels[0]); self.up=nn.ModuleList(); self.structure=nn.ModuleList(); self.depth=nn.ModuleList(); self.mix=nn.ModuleList()
        for a,b in zip(self.channels,self.channels[1:]):
            self.up.append(nn.Conv2d(a,4*b,1)); self.structure.append(nn.Conv2d(b,b,3,padding=1))
        for _ in range(styles):
            self.depth.append(nn.ModuleList(nn.Conv2d(b,b,3,padding=1,groups=b) for b in self.channels[1:])); self.mix.append(nn.ModuleList(nn.Conv2d(b,b,1) for b in self.channels[1:]))
        self.rgb=nn.ModuleList(nn.Conv2d(self.channels[-1],3,1) for _ in range(styles))
    def forward(self,z,s):
        x=F.gelu(self.seed(z)).reshape(len(z),self.channels[0],4,4)
        for i,(up,structure) in enumerate(zip(self.up,self.structure)):
            x=F.gelu(structure(F.pixel_shuffle(up(x),2))); x=x+self.mix[s][i](F.gelu(self.depth[s][i](x)))
        return torch.tanh(self.rgb[s](x))
class AcquisitionEncoder(nn.Module):
    def __init__(self):
        super().__init__(); self.body=nn.Sequential(nn.Conv2d(3,16,5,2,2),nn.GELU(),nn.Conv2d(16,24,3,2,1),nn.GELU(),nn.Conv2d(24,32,3,2,1),nn.GELU(),nn.Conv2d(32,48,3,2,1),nn.GELU(),nn.AdaptiveAvgPool2d((4,4)),nn.Flatten(),nn.Linear(768,2*Z))
    def forward(self,x):
        l=x[:,0:1]*.299+x[:,1:2]*.587+x[:,2:3]*.114
        m,v=self.body(torch.cat([l,l-F.avg_pool2d(l,7,1,3),l-torch.roll(l,1,-1)],1)).chunk(2,dim=-1)
        return m,v.clamp(-6,2)
class LatentTransport(nn.Module):
    """Owned global stochastic transport field, rectified-flow objective."""
    def __init__(self):
        super().__init__(); self.a=nn.Linear(Z,128); self.time=nn.Parameter(torch.zeros(128)); self.b=nn.Linear(128,128); self.c=nn.Linear(128,Z)
    def forward(self,x,t): return self.c(torch.tanh(self.b(torch.tanh(self.a(x)+t*self.time))))
def data(paths,size):
    out=[]
    for p in paths:
        with Image.open(p) as im: a=np.array(ImageOps.exif_transpose(im).convert('RGB').resize((size,size),Image.Resampling.LANCZOS),dtype=np.float32)
        out.append(torch.from_numpy(a.transpose(2,0,1)/127.5-1))
    return torch.stack(out)
def augment(x):
    b=len(x); theta=torch.zeros(b,2,3); theta[:,0,0]=torch.where(torch.rand(b)>.5,1.,-1.)*(.92+.16*torch.rand(b)); theta[:,1,1]=.92+.16*torch.rand(b); theta[:,:,2]=(torch.rand(b,2)-.5)*.10
    return F.grid_sample(x,F.affine_grid(theta,x.shape,align_corners=False),padding_mode='reflection',align_corners=False)
def loss_fn(pred,target):
    loss=(pred-target).abs().mean()
    for k in (2,4,8): loss=loss+.35*(F.avg_pool2d(pred,k)-F.avg_pool2d(target,k)).abs().mean()
    loss=loss+1.4*((pred[:,:,:,1:]-pred[:,:,:,:-1])-(target[:,:,:,1:]-target[:,:,:,:-1])).abs().mean()
    return loss+1.4*((pred[:,:,1:,:]-pred[:,:,:-1,:])-(target[:,:,1:,:]-target[:,:,:-1,:])).abs().mean()
class DetailCritic(nn.Module):
    """Local visual-frequency learning; discarded after knowledge acquisition."""
    def __init__(self):
        super().__init__(); self.body=nn.Sequential(nn.Conv2d(3,24,4,2,1),nn.LeakyReLU(.2),nn.Conv2d(24,32,4,2,1),nn.LeakyReLU(.2),nn.Conv2d(32,48,4,2,1),nn.LeakyReLU(.2),nn.Conv2d(48,1,3,padding=1))
    def forward(self,x): return self.body(x)
def acquire(groups,size,steps,seed):
    torch.manual_seed(seed); encoder=AcquisitionEncoder(); decoder=FieldDecoder(len(groups),size); flow=LatentTransport(); opt=torch.optim.AdamW(list(encoder.parameters())+list(decoder.parameters()),lr=.002,weight_decay=.0001)
    images=[data(paths,size) for paths in groups]; critics=nn.ModuleList(DetailCritic() for _ in groups); critic_opt=torch.optim.AdamW(critics.parameters(),lr=.0003,betas=(.5,.9)); losses=[]; start=time.monotonic()
    for i in range(steps):
        s=i%len(groups); bank=images[s]; x=augment(bank[torch.randint(len(bank),(3,))]); m,v=encoder(x); z=m+torch.randn_like(m)*torch.exp(v*.5); y=decoder(z,s)
        loss=loss_fn(y,x)+.0004*(m.square()+v.exp()-v-1).mean()
        if i>=steps//4:
            # A native decoder is learned from actual local reference appearances;
            # no pretrained discriminator or other external model is involved.
            critic=critics[s]; critic_opt.zero_grad(set_to_none=True)
            disc=F.relu(1-critic(x)).mean()+F.relu(1+critic(y.detach())).mean(); disc.backward(); critic_opt.step()
            for param in critic.parameters(): param.requires_grad_(False)
            loss=loss-.045*critic(y).mean()
        opt.zero_grad(set_to_none=True); loss.backward(); nn.utils.clip_grad_norm_(list(encoder.parameters())+list(decoder.parameters()),5.); opt.step()
        if i>=steps//4:
            for param in critics[s].parameters(): param.requires_grad_(True)
        if i%50==0 or i==steps-1:
            losses.append([i+1,round(float(loss.detach()),6)]); print('acquisition',i+1,'/',steps,losses[-1][1],flush=True)
    encoder.eval(); decoder.eval()
    with torch.no_grad():
        latents=torch.cat([encoder(augment(bank))[0] for bank in images for _ in range(80)]); mean=latents.mean(0); std=latents.std(0).clamp(min=.1); normalized=(latents-mean)/std
    opt=torch.optim.AdamW(flow.parameters(),lr=.002); flow_losses=[]
    for i in range(3500):
        target=normalized[torch.randint(len(normalized),(48,))]+.04*torch.randn(48,Z); noise=torch.randn_like(target); t=torch.rand(48,1); v=flow(noise*(1-t)+target*t,t); loss=(v-(target-noise)).square().mean(); opt.zero_grad(set_to_none=True); loss.backward(); opt.step()
        if i in (0,499,1499,3499): flow_losses.append([i+1,round(float(loss.detach()),6)])
    flow.eval(); print('acquisition seconds',round(time.monotonic()-start,1),'transport',flow_losses,flush=True)
    return decoder,flow,mean,std,dict(reconstruction_loss=losses,transport_loss=flow_losses,seconds=round(time.monotonic()-start,3),source_count=sum(map(len,groups)),full_frame_size=size,latent_examples=len(normalized),acquisition_steps=steps,transport_steps=3500,parameter_initialization='random; no pretrained components',detail_critic='local acquisition only')
def graph_and_tensors(dec,flow,mean,std,size):
    """Compile the owned architecture into native graph IR, not an external model."""
    common={}; appearances=[{} for _ in dec.rgb]; nodes=[]; bindings={}; slots=[]
    def weight(key,a): common[key]=np.asarray(a.detach().numpy() if isinstance(a,torch.Tensor) else a,dtype='<f4'); bindings[key]='ImageCore/'+key; return key
    def learned(key,layer): return [weight(key+'W',layer.weight),weight(key+'B',layer.bias)]
    def style(key,ls):
        for j,l in enumerate(ls):
            appearances[j][key+'W']=l.weight.detach().numpy().astype('<f4'); appearances[j][key+'B']=l.bias.detach().numpy().astype('<f4')
        slots.extend([key+'W',key+'B']); return [key+'W',key+'B']
    def op(name,typ,*inputs,**kw): nodes.append(dict(id=name,op=typ,inputs=list(inputs),**kw)); return name
    def lin(n,x,layer): return op(n,'linear',x,*layer)
    def conv(n,x,layer,k=1,groups=1): return op(n,'conv2d',x,*layer,strides=[1,1],dilations=[1,1],pads=[k//2]*4,groups=groups)
    fa,fb,fc=learned('FlowA',flow.a),learned('FlowB',flow.b),learned('FlowC',flow.c); timeW=weight('TimeDirection',flow.time); dt=weight('DeltaT',np.asarray(1/12,dtype='<f4')); x='Noise'
    for i in range(12):
        pre='T'+str(i); t=weight(pre+'Time',np.asarray((i+.5)/12,dtype='<f4')); h=lin(pre+'A',x,fa); h=op(pre+'T','add',h,op(pre+'TimeVector','multiply',timeW,t)); h=op(pre+'Act1','tanh',h); h=op(pre+'Act2','tanh',lin(pre+'B',h,fb)); v=lin(pre+'C',h,fc); x=op(pre+'Update','add',x,op(pre+'Step','multiply',v,dt))
    z=op('Content','add',op('Unnormalize','multiply',x,weight('LatentStd',std)),weight('LatentMean',mean))
    x=op('SeedGrid','reshape',op('SeedGelu','gelu',lin('Seed',z,learned('SeedLayer',dec.seed)),approximate='none'),shape=[1,dec.channels[0],4,4]); h=4
    for i,b in enumerate(dec.channels[1:]):
        pre='L'+str(i); x=conv(pre+'Expand',x,learned(pre+'Up',dec.up[i])); x=op(pre+'Split','reshape',x,shape=[1,b,2,2,h,h]); x=op(pre+'Shuffle','transpose',x,perm=[0,1,4,2,5,3]); h*=2; x=op(pre+'Grid','reshape',x,shape=[1,b,h,h]); x=op(pre+'StructureAct','gelu',conv(pre+'Structure',x,learned(pre+'Shared',dec.structure[i]),3),approximate='none'); d=conv(pre+'Depth',x,style(pre+'StyleDepth',[layers[i] for layers in dec.depth]),3,b); d=op(pre+'AppearanceAct','gelu',d,approximate='none'); d=conv(pre+'Appearance',d,style(pre+'StyleMix',[layers[i] for layers in dec.mix])); x=op(pre+'Joint','add',x,d)
    rgb=op('RGB','tanh',conv('Color',x,style('StyleColor',dec.rgb))); need(h==size,'decoder extent')
    graph=dict(version=1,backend='tensor-graph/reference-cpu-v1',inputs={'Noise':port([1,Z],IFACE+'/noise')},parameters=bindings,nodes=nodes,outputs={'rgb':dict(port([1,3,size,size],IFACE+'/rgb'),source=rgb),'content':dict(port([1,Z],IFACE+'/content'),source=z)})
    return graph,common,appearances,slots
def tensor_package(rt,out,name,profile,tensors,extra):
    p=out/(name+('.astk' if profile=='knowledge' else '.asterion')); new(rt,p,name,profile); raw=bytearray(); records=[]
    for k,a in tensors.items():
        a=np.asarray(a,dtype='<f4'); b=a.tobytes(); records.append(obj(k,'model:tensor',dict(version=1,resource='weights',offset=len(raw),shape=list(a.shape),dtype='f32le',sha256=digest(b)))); raw.extend(b)
    f=out/(name+'.temporary.bin'); f.write_bytes(raw)
    with RPC(rt,p,True) as r: author(r,resources=[{'name':'weights','path':str(f)}],objects=records+extra)
    f.unlink(); return p
def contract(name,facet,kind):
    return obj('Contract','knowledge:contract',{'version':1,'subject':{'title':name,'domain':'art.image.experimental'},'facets':{facet:{'target':name+'/'+facet,'interface':IFACE+'/'+kind,'type':'core:data','required':True}}})
def build_packages(rt,out,graph,common,appearances,slots,names,provenance):
    core=tensor_package(rt,out,'ImageCore','intelligence',common,[obj('Topology','core:data',graph),contract('ImageCore','Topology','topology')])
    with RPC(rt,core,True) as r: r.ask('compileAdd',expected=r.ask('inspect')['revision'],source='asterion 2; package ImageCore intelligence; export fn resolve(topology:json,appearance:json) -> list = vector(topology,appearance);')
    styles=[]
    for name,weights,prov in zip(names,appearances,provenance):
        need(set(weights)==set(slots),'style tensor slot mismatch'); bindings={k:name+'/'+k for k in slots}
        p=tensor_package(rt,out,name,'knowledge',weights,[obj('Bindings','core:data',bindings),obj('Provenance','core:data',prov),contract(name,'Bindings','appearance')]); styles.append(p)
    return core,styles
def generate(rt,out,core,style,seed):
    """Native runtime executes every flow and learned synthesis operation."""
    name=style.stem+'S'+str(seed); app=out/(name+'.asterion'); png=out/(name+'.png'); new(rt,app,name,'intelligence'); cp,sp=pin(rt,core),pin(rt,style)
    plan=obj('Composition','knowledge:composition',dict(version=1,members={'core':{'contract':'ImageCore/Contract'},'appearance':{'contract':style.stem+'/Contract'}},bindings={'topology':dict(member='core',facet='Topology',interface=IFACE+'/topology',type='core:data',delivery='value'),'appearance':dict(member='appearance',facet='Bindings',interface=IFACE+'/appearance',type='core:data',delivery='value')},execution=dict(kind='core',target='ImageCore/resolve')))
    noise=np.random.default_rng(seed).standard_normal((1,Z)).astype('<f4'); noise_file=out/(name+'.noise'); noise_file.write_bytes(noise.tobytes())
    with RPC(rt,app,True) as r:
        rev=author(r,embedded=[{'path':str(core),'revision':cp['revision'],'link':True},{'path':str(style),'revision':sp['revision'],'link':True}],objects=[plan])['revision']; q=dict(address=name+'/Composition',expected=rev,inputs={},seed=seed)
        comp=r.ask('knowledgeCompose',**q); need(not comp['losses'] and comp['sourceAuthorityPreserved'],'knowledge lost'); saved=r.ask('knowledgeApply',**q,id='ResolvedKnowledge'); need(saved['committed'],'resolution not committed')
        graph,bindings=saved['result']; need(not(set(bindings)&set(graph['parameters'])),'slot collision'); graph['parameters'].update(bindings)
        rev=author(r,resources=[{'name':'noise','path':str(noise_file)}],objects=[obj('Generator','model:graph',graph),obj('Noise','model:tensor',dict(version=1,resource='noise',shape=[1,Z],dtype='f32le',interface=IFACE+'/noise',sha256=sha(noise_file)))])['revision']
        desc=r.ask('modelGraph',address=name+'/Generator',executionBudget=BUDGET); need(desc['requestedBinaryExecution']['withinBudgets'],'native graph exceeds budget')
        t=time.monotonic(); generated=r.ask('modelMaterialize',expected=rev,address=name+'/Generator',id='Generated',conditioning={'Noise':{'tensor':name+'/Noise'}},executionBudget=BUDGET); seconds=time.monotonic()-t; need(generated['committed'],'native materialization failed')
        arrays={}; hashes={}
        for k in ('rgb','content'):
            addr=name+'/Generated.Output.'+k; d=r.ask('tensorDescribe',address=addr); dest=out/(name+'.'+k+'.temporary.bin'); r.ask('tensorExport',address=addr,expected=d['revision'],sha256=d['sha256'],maxBytes=d['byteLength'],path=str(dest)); need(sha(dest)==d['sha256'],'binary digest mismatch'); arrays[k]=np.fromfile(dest,dtype='<f4').reshape(d['shape']); hashes[k]=d['sha256']; dest.unlink()
        need(np.isfinite(arrays['rgb']).all(),'nonfinite raster'); pixels=np.rint(np.clip((arrays['rgb'][0].transpose(1,2,0)+1)*127.5,0,255)).astype(np.uint8); Image.fromarray(pixels).save(png)
        author(r,resources=[{'name':'artwork','path':str(png)}],objects=[obj('Artwork','media:image',{'mime':'image/png','resource':'artwork'}),obj('GenerationEvidence','core:data',dict(noiseSha256=sha(noise_file),rgbSha256=hashes['rgb'],contentSha256=hashes['content'],pngSha256=sha(png),seed=seed,coreRevision=cp['revision'],appearanceRevision=sp['revision'],runtimeSha256=sha(rt)))])
        need(r.ask('knowledgeReplay',id='ResolvedKnowledge')['verified'],'native knowledge replay')
    noise_file.unlink(); need(pin(rt,core)==cp and pin(rt,style)==sp,'source file changed')
    result=dict(package=pin(rt,app),png=png.name,seed=seed,noise=digest(noise.tobytes()),content=hashes['content'],rgb=hashes['rgb'],png_sha256=sha(png),native_seconds=round(seconds,3),native_graph_nodes=len(graph['nodes']),native_graph_parameters=len(graph['parameters'])); print('native generated',png.name,result['native_seconds'],'s',flush=True); return result
def main():
    p=argparse.ArgumentParser(description=__doc__); p.add_argument('--runtime',type=Path,required=True); p.add_argument('--output',type=Path,required=True); p.add_argument('--style',action='append',default=[],help='Name=/local/source1,/local/source2'); p.add_argument('--steps',type=int,default=500); p.add_argument('--size',type=int,choices=[64,128,256],default=128); p.add_argument('--threads',type=int,default=4); p.add_argument('--seed',type=int,default=8237); a=p.parse_args()
    torch.set_num_threads(a.threads); torch.set_num_interop_threads(1); rt=a.runtime.resolve(); out=a.output.resolve(); out.mkdir(parents=True,exist_ok=False); names=[]; groups=[]
    for spec in a.style:
        name,files=spec.split('=',1); need(name.isalnum() and name[0].isalpha() and name not in names and name!='ImageCore','style identity'); names.append(name); groups.append([Path(f).resolve() for f in files.split(',')]); need(all(f.is_file() for f in groups[-1]),'missing source')
    need(len(groups)>=2 and all(len(g)>=2 for g in groups),'two independent reference groups required'); report={'runtime_sha256':sha(rt),'status':'started','source_count':sum(map(len,groups)),'resolution':a.size,'no_inherited_model':True,'generation_backend':'native Asterion modelMaterialize','artistic_acceptance':'not established'}
    def save(): (out/'report.json').write_text(json.dumps(report,indent=2,allow_nan=False)+'\n')
    save()
    try:
        dec,flow,mean,std,metrics=acquire(groups,a.size,a.steps,a.seed); report['acquisition']=metrics; save(); graph,common,styles,slots=graph_and_tensors(dec,flow,mean,std,a.size)
        prov=[dict(kind='local reference-derived experimental operators',sourceSha256=[sha(f) for f in group],sourceCount=len(group),notCanonicalStyle=True) for group in groups]; core,files=build_packages(rt,out,graph,common,styles,slots,names,prov); report['core']=pin(rt,core); report['appearance_packages']=[pin(rt,p) for p in files]; report['acquired_parameters']=sum(x.size for x in common.values())+sum(x.size for g in styles for x in g.values()); report['status']='native_graph_packages_created'; save(); report['outputs']=[]
        for s in (27,613):
            for f in files: report['outputs'].append(generate(rt,out,core,f,s)); save()
        for s in (27,613):
            rs=[r for r in report['outputs'] if r['seed']==s]; need(len({r['content'] for r in rs})==1,'style switch changed shared content'); need(len({r['rgb'] for r in rs})==len(rs),'appearance tensors had no output effect')
        need(len({r['content'] for r in report['outputs']})==2,'seed did not change content'); first=report['outputs'][0]; app=out/first['package']['path']
        with RPC(rt,app,True) as r:
            rev=r.ask('inspect')['revision']; result=r.ask('modelMaterialize',expected=rev,address=app.stem+'/Generator',id='Replay',conditioning={'Noise':{'tensor':app.stem+'/Noise'}},executionBudget=BUDGET); need(result['outputs']['rgb']['sha256']==first['rgb'],'native RGB replay mismatch'); need(result['outputs']['content']['sha256']==first['content'],'native latent replay mismatch')
        first['package']=pin(rt,app); report['exact_native_graph_replay']=True; report['status']='native_generation_executed'; save()
    except Exception as e:
        report['status']='failed'; report['error']=str(e); save(); raise
if __name__=='__main__': main()
