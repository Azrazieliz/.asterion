#!/usr/bin/env python3
"""Disposable Asterion experiment: independent native knowledge -> modified
pretrained-component denoising -> new pixels, with an unmodified control.

No external inference API, input image, image-to-image, training or pipeline
wrapper. A host numerical backend executes the inherited U-Net, text encoder
and VAE; it replaces cross-attention and owns the denoising/feedback loop.
The native engine composes and executes pinned knowledge and stores receipts.
This is a narrow causal experiment, not an accepted anime intelligence.
"""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import subprocess
import time

from asterion.native_model import NativeModel

MODEL = "nota-ai/bk-sdm-tiny"
MODEL_PIN_PREFIX = "0364108"
PROMPT = ("detailed anime illustration of an adult woman wearing a long coat, "
          "standing beside a mountain lake, flowering trees, fine linework")
SEED = 41327
IFACE = "trial/visual-knowledge-v1"

def sha(path):
    with Path(path).open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()

def require(condition, message):
    if not condition:
        raise RuntimeError(message)

def obj(name, kind, value):
    return {"id":name,"type":kind,"refs":[],"authority":"fixed","value":value}

def new(runtime, path, name, profile):
    subprocess.run([str(runtime),"new",str(path),name,profile],check=True,
                   capture_output=True,text=True)

def author(rpc, **fields):
    return rpc.ask("author", expected=rpc.ask("inspect")["revision"], **fields)

def record(runtime, path):
    with NativeModel(runtime,path) as rpc:
        require(rpc.ask("verify")["verified"], "package verification failed")
        return {"path":path.name,"revision":rpc.initial["revision"],"sha256":sha(path)}

def knowledge(runtime, directory, name, role, data):
    path=directory/(name+".astk")
    new(runtime,path,name,"knowledge")
    with NativeModel(runtime,path,edit=True) as rpc:
        author(rpc, objects=[
            obj("Data","core:data",data),
            obj("Contract","knowledge:contract",{
                "version":1,"subject":{"domain":"trial."+role,"title":name},
                "facets":{"data":{"target":name+"/Data","type":"core:data",
                                  "interface":IFACE+"/"+role,"required":True}}
            })])
    return path,record(runtime,path)

def make_resolver(runtime, directory):
    path=directory/"TrialIntelligence.asterion"
    new(runtime,path,"TrialIntelligence","intelligence")
    # Actual executable native operation, not a JSON-to-prompt conversion.
    # All values are integral thousandths; output order is explicit.
    source = (
        "asterion 2; package TrialIntelligence intelligence; "
        "export fn resolve(layout:json, appearance:json, policy:json) -> list = "
        "vector(field(layout,\"x\"),field(layout,\"y\"),field(layout,\"spread\"),"
        "field(layout,\"strength\") * field(policy,\"routing\") / 1000,"
        "field(appearance,\"r\"),field(appearance,\"g\"),field(appearance,\"b\"),"
        "field(appearance,\"contrast\"),"
        "field(appearance,\"strength\") * field(policy,\"feedback\") / 1000);"
    )
    # Use integer quotient (native language does not require floating division).
    source=source.replace('field(layout,"strength") * field(policy,"routing") / 1000',
                          'quot(field(layout,"strength") * field(policy,"routing"),1000)')
    source=source.replace('field(appearance,"strength") * field(policy,"feedback") / 1000',
                          'quot(field(appearance,"strength") * field(policy,"feedback"),1000)')
    with NativeModel(runtime,path,edit=True) as rpc:
        author(rpc,objects=[obj("BackendContract","core:data",{
            "version":1,"backend":"trial/modified-denoiser-v1",
            "knowledgePort":["x","y","spread","routing","red","green","blue","contrast","feedback"],
            "unit":"thousandths","input":"seeded Gaussian latent",
            "stages":["token-encoding","cross-attention-spatial-routing",
                      "DDIM-integration","decoded-clean-estimate-feedback","RGB-decode"],
            "scope":"experimental host numerical backend; no external inference"
        })])
        rpc.ask("compileAdd",expected=rpc.ask("inspect")["revision"],source=source)
    return path,record(runtime,path)

def application(runtime,directory,name,members,resolver):
    path=directory/(name+".asterion")
    new(runtime,path,name,"intelligence")
    bindings={}
    contracts={}
    embedded=[]
    for role,(p,rec) in members.items():
        contracts[role]={"contract":p.stem+"/Contract"}
        bindings[role]={"member":role,"facet":"data","type":"core:data",
                        "interface":IFACE+"/"+role,"delivery":"value"}
        embedded.append({"path":str(p),"revision":rec["revision"],"link":True})
    p,rec=resolver
    embedded.append({"path":str(p),"revision":rec["revision"],"link":True})
    plan=obj("Composition","knowledge:composition",{
        "version":1,"members":contracts,"bindings":bindings,
        "execution":{"kind":"core","target":"TrialIntelligence/resolve"}})
    with NativeModel(runtime,path,edit=True) as rpc:
        revision=author(rpc,objects=[plan],embedded=embedded)["revision"]
        base={"address":name+"/Composition","expected":revision,"inputs":{},"seed":SEED}
        composition=rpc.ask("knowledgeCompose",**base)
        require(not composition["losses"] and composition["sourceAuthorityPreserved"],
                "lossy native composition")
        for role,(_,rec) in members.items():
            require(composition["bindings"][role]["source"]["revision"]==rec["revision"],
                    "incorrect independent source pin")
        a=rpc.ask("knowledgeApply",**base)
        b=rpc.ask("knowledgeApply",**base)
        require(a==b and not a["committed"],"native deterministic temporary computation")
        try:
            rpc.ask("knowledgeApply",**{**base,"inputs":{"layout":{"x":500}}})
        except ValueError as exc:
            require("E_AUTHORITY" in str(exc), "unexpected override failure")
        else:
            raise RuntimeError("protected knowledge was overridden")
        saved=rpc.ask("knowledgeApply",**base,id="ResolvedKnowledge")
        require(saved["committed"] and saved["result"]==a["result"],"native persisted result")
        values=saved["result"]
    with NativeModel(runtime,path) as rpc:
        replay=rpc.ask("knowledgeReplay",id="ResolvedKnowledge")
        require(replay["verified"],"native replay failed")
    require(len(values)==9 and all(type(x) is int for x in values),"typed knowledge port")
    return path,values,{"resolved":values,"composition":composition,"application":saved,
                       "replay":replay}

def component_paths():
    from huggingface_hub import HfApi,snapshot_download
    supplied=os.environ.get("ASTERION_TRIAL_COMPONENTS")
    if supplied:
        root=Path(supplied).resolve()
        revision="caller-supplied-local"
    else:
        info=HfApi().model_info(MODEL,revision="main")
        require(info.sha.startswith(MODEL_PIN_PREFIX),"publisher revision changed; no silent upgrade")
        revision=info.sha
        root=Path(snapshot_download(MODEL,revision=revision,allow_patterns=[
            "unet/config.json","unet/diffusion_pytorch_model.fp16.safetensors",
            "vae/config.json","vae/diffusion_pytorch_model.fp16.safetensors",
            "text_encoder/config.json","text_encoder/model.fp16.safetensors",
            "tokenizer/*","scheduler/scheduler_config.json"]))
    paths=[root/"unet/diffusion_pytorch_model.fp16.safetensors",
           root/"vae/diffusion_pytorch_model.fp16.safetensors",
           root/"text_encoder/model.fp16.safetensors"]
    require(all(p.is_file() for p in paths),"missing real component weights; no fallback")
    pins={str(p.relative_to(root)):sha(p) for p in sorted(root.rglob("*")) if p.is_file()}
    return root,{"repository":MODEL,"revision":revision,"sha256":pins}

def load_components(root):
    import torch
    from diffusers import UNet2DConditionModel, AutoencoderKL
    from transformers import CLIPTokenizer, CLIPTextModel
    # Deliberately load independent components, NOT StableDiffusionPipeline.
    unet=UNet2DConditionModel.from_pretrained(root/"unet",variant="fp16",
        use_safetensors=True,local_files_only=True,torch_dtype=torch.float32)
    vae=AutoencoderKL.from_pretrained(root/"vae",variant="fp16",
        use_safetensors=True,local_files_only=True,torch_dtype=torch.float32)
    text=CLIPTextModel.from_pretrained(root/"text_encoder",variant="fp16",
        use_safetensors=True,local_files_only=True,torch_dtype=torch.float32)
    tokenizer=CLIPTokenizer.from_pretrained(root/"tokenizer",local_files_only=True)
    for part in (unet,vae,text):
        part.eval()
        part.requires_grad_(False)
    return unet,vae,text,tokenizer

class RoutedAttention:
    """Replace cross-attention computation itself with knowledge-dependent
    position/token logit routing. The inherited Q/K/V and projection weights
    are retained. Self-attention is unchanged.
    """
    def __init__(self, token_positions, knowledge, audit):
        self.tokens=token_positions
        self.k=knowledge
        self.audit=audit
    def __call__(self, attn, hidden_states, encoder_hidden_states=None,
                 attention_mask=None, temb=None, *args, **kwargs):
        import torch
        import torch.nn.functional as F
        residual=hidden_states
        if attn.spatial_norm is not None:
            hidden_states=attn.spatial_norm(hidden_states,temb)
        nd=hidden_states.ndim
        if nd==4:
            b,c,h,w=hidden_states.shape
            hidden_states=hidden_states.view(b,c,h*w).transpose(1,2)
        else:
            b,seq,_=hidden_states.shape
            h=w=math.isqrt(seq)
        if attn.group_norm is not None:
            hidden_states=attn.group_norm(hidden_states.transpose(1,2)).transpose(1,2)
        require(encoder_hidden_states is not None,"cross attention requires context")
        if attn.norm_cross:
            encoder_hidden_states=attn.norm_encoder_hidden_states(encoder_hidden_states)
        q,k,v=attn.to_q(hidden_states),attn.to_k(encoder_hidden_states),attn.to_v(encoder_hidden_states)
        heads=attn.heads
        q=q.reshape(b,-1,heads,q.shape[-1]//heads).transpose(1,2)
        k=k.reshape(b,-1,heads,k.shape[-1]//heads).transpose(1,2)
        v=v.reshape(b,-1,heads,v.shape[-1]//heads).transpose(1,2)
        if getattr(attn,"norm_q",None) is not None: q=attn.norm_q(q)
        if getattr(attn,"norm_k",None) is not None: k=attn.norm_k(k)
        bias=None
        if attention_mask is not None:
            bias=attn.prepare_attention_mask(attention_mask,k.shape[-2],b)
            bias=bias.view(b,heads,-1,bias.shape[-1]).to(q.dtype)
        if self.k is not None and h*w==q.shape[-2]:
            cx,cy,spread,strength=self.k[:4]
            require(0<=cx<=1000 and 0<=cy<=1000 and 0<spread<=1000,
                    "invalid knowledge spatial domain")
            yy,xx=torch.meshgrid(torch.linspace(0,1,h,device=q.device,dtype=q.dtype),
                                 torch.linspace(0,1,w,device=q.device,dtype=q.dtype),
                                 indexing="ij")
            field=torch.exp(-((xx-cx/1000)**2+(yy-cy/1000)**2)/(2*(spread/1000)**2)).flatten()
            route=torch.zeros((b,1,h*w,k.shape[-2]),dtype=q.dtype,device=q.device)
            # Classifier-free unconditional half remains unmodified.
            for token in self.tokens["woman"]:
                route[-1,0,:,token]=(2*field-1)*(strength/1000)
            for token in self.tokens["lake"]:
                route[-1,0,:,token]=(1-2*field)*(strength/1000)*0.55
            bias=route if bias is None else bias+route
            self.audit["routed_calls"]+=1
            self.audit["max_logit_bias"]=max(self.audit["max_logit_bias"],float(route.abs().max()))
            # Directly observe the changed attention values, before any pixels exist.
            if self.audit["attention_delta"] is None:
                unmodified=F.scaled_dot_product_attention(q,k,v,dropout_p=0.,scale=attn.scale)
                modified=F.scaled_dot_product_attention(q,k,v,attn_mask=bias,dropout_p=0.,scale=attn.scale)
                self.audit["attention_delta"]=float((modified-unmodified).abs().max())
        hidden_states=F.scaled_dot_product_attention(q,k,v,attn_mask=bias,dropout_p=0.,scale=attn.scale)
        hidden_states=hidden_states.transpose(1,2).reshape(b,-1,heads*q.shape[-1]).to(q.dtype)
        hidden_states=attn.to_out[0](hidden_states)
        hidden_states=attn.to_out[1](hidden_states)
        if nd==4: hidden_states=hidden_states.transpose(-1,-2).reshape(b,c,h,w)
        if attn.residual_connection: hidden_states=hidden_states+residual
        return hidden_states/attn.rescale_output_factor

def find_tokens(tokenizer,ids,word):
    needle=tokenizer(word,add_special_tokens=False).input_ids
    matches=[]
    for i in range(len(ids)-len(needle)+1):
        if ids[i:i+len(needle)]==needle:
            matches.extend(range(i,i+len(needle)))
    require(matches,"test subject token not present: "+word)
    return matches

def image_tensor(vae,x):
    return vae.decode(x/vae.config.scaling_factor).sample

def palette_loss(rgb,knowledge):
    import torch
    # rgb [-1,1] -> [0,1], objective measured during denoising, not a final filter.
    image=(rgb/2+0.5).clamp(0,1)
    target=torch.tensor(knowledge[4:7],dtype=image.dtype,device=image.device)/1000
    mean=image.mean(dim=(0,2,3))
    spread=image.std(dim=(0,2,3),unbiased=False).mean()
    return ((mean-target)**2).mean()+0.5*(spread-knowledge[7]/1000)**2

def synthesize(root,parts,knowledge,size,steps,path):
    import torch
    import numpy as np
    from PIL import Image
    from diffusers import DDIMScheduler
    unet,vae,text,tokenizer=parts
    scheduler=DDIMScheduler.from_config(json.loads((root/"scheduler/scheduler_config.json").read_text()),
                                        clip_sample=False,prediction_type="epsilon")
    scheduler.set_timesteps(steps)
    tokens=tokenizer(["",PROMPT],padding="max_length",max_length=tokenizer.model_max_length,
                     truncation=True,return_tensors="pt")
    token_positions={word:find_tokens(tokenizer,tokens.input_ids[1].tolist(),word)
                     for word in ("woman","lake")}
    with torch.no_grad(): context=text(tokens.input_ids)[0]
    audit={"routed_calls":0,"max_logit_bias":0.0,"attention_delta":None,"feedback":[]}
    original=dict(unet.attn_processors)
    try:
        # Keep the original attention processor for control and all self-attention.
        if knowledge is not None:
            unet.set_attn_processor({name:(RoutedAttention(token_positions,knowledge,audit)
                if name.endswith("attn2.processor") else processor)
                for name,processor in original.items()})
        gen=torch.Generator(device="cpu").manual_seed(SEED)
        x=torch.randn((1,unet.config.in_channels,size//8,size//8),generator=gen)
        noise_sha=hashlib.sha256(x.numpy().tobytes()).hexdigest()
        x=x*scheduler.init_noise_sigma
        start=time.monotonic()
        for i,t in enumerate(scheduler.timesteps):
            with torch.no_grad():
                model_input=scheduler.scale_model_input(torch.cat([x,x]),t)
                both=unet(model_input,t,encoder_hidden_states=context).sample
                eps0,eps1=both.chunk(2)
                eps=eps0+7.5*(eps1-eps0)
            # Add explicit decoded-image gradient to the denoiser, never
            # recolor its final output. Freeze every inherited model parameter.
            if knowledge is not None and knowledge[8]>0 and i in {steps//2,steps*3//4,steps-2}:
                alpha=scheduler.alphas_cumprod[t].to(x.dtype)
                with torch.enable_grad():
                    z=x.detach().requires_grad_(True)
                    predicted_clean=(z-(1-alpha).sqrt()*eps.detach())/alpha.sqrt()
                    loss=palette_loss(image_tensor(vae,predicted_clean),knowledge)
                    gradient,=torch.autograd.grad(loss,z)
                require(torch.isfinite(gradient).all().item(),"nonfinite image feedback")
                # RMS-normalize the update and bound its magnitude.
                rms=gradient.square().mean().sqrt()
                update=(gradient/(rms+1e-8)*(knowledge[8]/1000)*0.15*(1-alpha).sqrt()).detach()
                eps=eps+update
                audit["feedback"].append({"step":i,"loss":float(loss.detach()),
                                          "rms_update":float(update.square().mean().sqrt())})
            with torch.no_grad(): x=scheduler.step(eps,t,x,eta=0).prev_sample
            require(torch.isfinite(x).all().item(),"nonfinite denoised latent")
            print(path.stem, i+1, "/",steps,flush=True)
        with torch.no_grad():
            rgb=(image_tensor(vae,x)[0]/2+0.5).clamp(0,1)
        pixels=(rgb.permute(1,2,0).numpy()*255).round().astype(np.uint8)
        Image.fromarray(pixels,"RGB").save(path)
        audit.update({"elapsed_seconds":time.monotonic()-start,"initial_noise_sha256":noise_sha,
                      "rgb_mean":rgb.mean(dim=(1,2)).tolist(),"latent_sha256":hashlib.sha256(x.numpy().tobytes()).hexdigest(),
                      "png_sha256":sha(path),"size":list(pixels.shape[:2]),
                      "feedback_objective":float(palette_loss(rgb[None]*2-1,knowledge)) if knowledge else None})
        if knowledge:
            require(audit["routed_calls"]>0 and audit["attention_delta"] is not None and audit["attention_delta"]>0,
                    "knowledge did not change internal attention")
            require(audit["feedback"] and all(e["rms_update"]>0 for e in audit["feedback"]),
                    "knowledge did not change numerical feedback")
        return audit
    finally:
        unet.set_attn_processor(dict(original))

def persist(runtime,path,png,audit,model_pin):
    # Store real generated output as a native media:image and exact binary.
    with NativeModel(runtime,path,edit=True) as rpc:
        author(rpc,resources=[{"name":"generated","path":str(png)}],objects=[
            obj("Artwork","media:image",{"mime":"image/png","resource":"generated"}),
            obj("ArtworkBytes","core:binary",{"version":1,"resource":"generated","sha256":sha(png),
                "byteLength":png.stat().st_size,"interface":"trial/generated-png-v1","contract":{"mime":"image/png"}}),
            # Native canonical core stores safe integers, not raw floats.
            obj("GenerationEvidence","core:data",{"json":json.dumps(audit,allow_nan=False,sort_keys=True),
                "componentSource":model_pin,"input":"new Gaussian noise","prompt":PROMPT,"seed":SEED})])
    with NativeModel(runtime,path) as rpc:
        require(rpc.ask("verify")["verified"],"generated native package did not verify")
        require(rpc.ask("knowledgeReplay",id="ResolvedKnowledge")["verified"],"final head native knowledge replay failed")
        binary=rpc.ask("object",id="ArtworkBytes")["value"]
        require(binary["sha256"]==sha(png),"generated PNG pin differs")
    return record(runtime,path)

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runtime",required=True,type=Path)
    parser.add_argument("--output",required=True,type=Path)
    parser.add_argument("--size",type=int,default=384)
    parser.add_argument("--steps",type=int,default=18)
    parser.add_argument("--threads",type=int,default=4)
    args=parser.parse_args()
    require(256<=args.size<=512 and args.size%64==0 and 8<=args.steps<=50,"bounded trial dimensions")
    runtime=args.runtime.resolve()
    out=args.output.resolve()
    out.mkdir(parents=True,exist_ok=False)
    report={"scope":"unqualified research trial", "runtime_sha256":sha(runtime),
            "source_commit":os.environ.get("GITHUB_SHA","local"),"prompt":PROMPT,"seed":SEED}
    report_file=out/"report.json"
    def save(): report_file.write_text(json.dumps(report,indent=2,allow_nan=False)+"\n")
    try:
        # Intentionally simple, non-canonical operational fixtures, not a claim
        # of extracting a complete artistic style from user references.
        left=knowledge(runtime,out,"LeftLayout","layout",{"x":260,"y":500,"spread":240,"strength":2500})
        right=knowledge(runtime,out,"RightLayout","layout",{"x":740,"y":500,"spread":240,"strength":2500})
        cool=knowledge(runtime,out,"CoolAppearance","appearance",{"r":300,"g":470,"b":700,"contrast":260,"strength":900})
        warm=knowledge(runtime,out,"WarmAppearance","appearance",{"r":710,"g":470,"b":260,"contrast":260,"strength":900})
        policy=knowledge(runtime,out,"GenerationPolicy","policy",{"routing":1000,"feedback":1000})
        resolver=make_resolver(runtime,out)
        cases={}
        for name,layout,style in [("CoolLeft",left,cool),("WarmLeft",left,warm),("CoolRight",right,cool)]:
            p,values,evidence=application(runtime,out,name,{"layout":layout,"appearance":style,"policy":policy},resolver)
            cases[name]=(p,values,evidence)
        a,b,c=(cases[n][1] for n in ("CoolLeft","WarmLeft","CoolRight"))
        require(a[:4]==b[:4] and a[4:8]!=b[4:8] and a[4:]==c[4:] and a[:4]!=c[:4],
                "independent controlled intervention failed")
        report["native_knowledge"]={name:e for name,(_,_,e) in cases.items()}
        report["source_packages"]=[r for _,r in (left,right,cool,warm,policy,resolver)]
        report["status"]="native_knowledge_executed"
        save()
        import torch
        torch.set_num_threads(args.threads)
        torch.set_num_interop_threads(1)
        torch.manual_seed(SEED)
        root,model_pin=component_paths()
        report["components"]=model_pin
        report["status"]="component_files_verified"
        save()
        parts=load_components(root)
        report["parameter_counts"]={k:sum(p.numel() for p in m.parameters())
            for k,m in zip(("denoiser","decoder","text_encoder"),parts[:3])}
        report["outputs"]={}
        baseline=out/"Baseline.png"
        report["outputs"]["Baseline"]=synthesize(root,parts,None,args.size,args.steps,baseline)
        save()
        for name,(p,values,_) in cases.items():
            png=out/(name+".png")
            audit=synthesize(root,parts,values,args.size,args.steps,png)
            report["outputs"][name]=audit
            report["outputs"][name]["native_package"]=persist(runtime,p,png,audit,model_pin)
            save()
        output=list(report["outputs"].values())
        require(len({o["initial_noise_sha256"] for o in output})==1,"same-seed control violated")
        require(len({o["latent_sha256"] for o in output})==len(output),"generation interventions identical")
        require(len({o["png_sha256"] for o in output})==len(output),"image interventions identical")
        for p,r in (left,right,cool,warm,policy,resolver):
            require(record(runtime,p)==r,"source package changed")
        import numpy as np
        from PIL import Image,ImageDraw
        names=["Baseline","CoolLeft","WarmLeft","CoolRight"]
        ims=[Image.open(out/(n+".png")).convert("RGB") for n in names]
        baseline_rgb=np.asarray(ims[0],dtype=np.float32)/255
        report["mean_absolute_pixel_difference_from_baseline"]={
            n:float(np.abs(np.asarray(im,dtype=np.float32)/255-baseline_rgb).mean())
            for n,im in zip(names,ims)}
        for name in names[1:]:
            rgb_mean=report["outputs"]["Baseline"]["rgb_mean"]
            target=np.asarray(cases[name][1][4:7])/1000
            baseline_distance=float(np.square(np.asarray(rgb_mean)-target).mean())
            actual_distance=float(np.square(np.asarray(report["outputs"][name]["rgb_mean"])-target).mean())
            report["outputs"][name]["palette_target_error"]={"baseline":baseline_distance,"actual":actual_distance,
                                                            "improved":actual_distance<baseline_distance}
        canvas=Image.new("RGB",(2*args.size,2*(args.size+26)),"white")
        draw=ImageDraw.Draw(canvas)
        for i,(name,im) in enumerate(zip(names,ims)):
            x=(i%2)*args.size;y=(i//2)*(args.size+26)
            draw.text((x+7,y+6),name,fill="black")
            canvas.paste(im,(x,y+26))
        canvas.save(out/"Comparison.png")
        report["status"]="computational_trial_executed"
        report["artistic_acceptance"]="not evaluated; inspect full images"
        save()
    except Exception as exc:
        report["failure"]={"type":type(exc).__name__,"message":str(exc)}
        report["status"]="failed"
        save()
        raise

if __name__=="__main__":
    main()
