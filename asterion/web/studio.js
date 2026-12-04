const token=location.hash.slice(1)||sessionStorage.getItem("asterion.session")||"";
sessionStorage.setItem("asterion.session",token);
history.replaceState(null,"",location.pathname);
const by=id=>document.getElementById(id);
async function rpc(method,params={}) {
  const response=await fetch("/session",{method:"POST",headers:{"Content-Type":"application/json","X-Asterion":token},body:JSON.stringify({method,params})});
  const body=await response.json();
  if(!body.ok) throw new Error(body.code+" · "+body.message);
  return body.result;
}
const el=(tag,text)=>{const n=document.createElement(tag);if(text!==undefined)n.textContent=text;return n};
const action=(text,fn)=>{const b=el("button",text);b.onclick=()=>Promise.resolve(fn()).catch(error);return b};
const error=e=>by("status").textContent=e.message;
let packages,cap,rows,address,object,frame,generation=0,timer,angle=.32,tilt=.2;
function stop(){clearInterval(timer);timer=null;by("play").textContent="Play"}
function table(data){
  if(!data.length)return el("p","No matching rows.");
  const t=el("table"),keys=Object.keys(data[0]),h=el("tr");
  for(const key of keys)h.append(el("th",key));t.append(h);
  for(const row of data){const tr=el("tr");for(const key of keys)tr.append(el("td",typeof row[key]==="object"?JSON.stringify(row[key]):row[key]));t.append(tr)}
  return t;
}
function graph(){
  const box=el("div");
  for(const ref of object.refs){const b=action(ref.relation+" → "+ref.target,()=>select(ref.target));box.append(b)}
  return box;
}
function draw(canvas,value){
  const c=canvas.getContext("2d"),w=canvas.width,h=canvas.height;c.fillStyle="#111917";c.fillRect(0,0,w,h);
  if(Array.isArray(value)){
    const max=Math.max(1,...value.map(Math.abs));c.strokeStyle="#b9ddaf";c.lineWidth=3;c.beginPath();
    value.forEach((v,i)=>{const x=18+i*(w-36)/Math.max(1,value.length-1),y=h/2-v*h*.40/max;i?c.lineTo(x,y):c.moveTo(x,y)});c.stroke();
  } else if(value.vertices && value.faces){
    const pts=value.vertices.map(([x,y,z])=>{const s=x*Math.sin(angle)+z*Math.cos(angle);return [x*Math.cos(angle)-z*Math.sin(angle),y*Math.cos(tilt)-s*Math.sin(tilt),s*Math.cos(tilt)+y*Math.sin(tilt)]});
    const xs=pts.map(p=>p[0]),ys=pts.map(p=>p[1]),x0=Math.min(...xs),x1=Math.max(...xs),y0=Math.min(...ys),y1=Math.max(...ys);
    const scale=.8*Math.min(w/Math.max(1,x1-x0),h/Math.max(1,y1-y0));
    const faces=value.faces.map((v,i)=>({v,i,z:v.reduce((s,n)=>s+pts[n][2],0)})).sort((a,b)=>a.z-b.z);
    const palette=["#709ca2","#c6a567","#99b9a2"];
    for(const {v,i} of faces){c.beginPath();v.forEach((n,j)=>{const [x,y]=pts[n],px=w/2+(x-(x0+x1)/2)*scale,py=h/2+(y-(y0+y1)/2)*scale;j?c.lineTo(px,py):c.moveTo(px,py)});c.closePath();c.fillStyle=palette[(value.materials?.[i]??0)%palette.length];c.fill();c.strokeStyle="#253933";c.lineWidth=.65;c.stroke()}
  } else throw new Error("E_MATERIALIZATION · Unsupported frame");
}
async function renderView(view,epoch){
  const surface=by("surface");
  if(view.kind==="page"){
    for(const block of view.blocks){if(block.kind==="paragraph")surface.append(el("p",block.text));else if(block.kind==="object")surface.append(action(block.label,()=>select(block.target)))}
  } else if(view.kind==="table"){
    const f=el("form"),input=el("input");input.type="number";input.value=view.initial;input.setAttribute("aria-label",view.parameter);
    const output=el("div");const run=async()=>{const r=await rpc("preview",{entry:view.entry,inputs:{[view.parameter]:Number(input.value)}});if(epoch===generation)output.replaceChildren(table(r.result))};
    const label=el("label",view.parameter);label.append(input);f.append(label);f.onsubmit=e=>{e.preventDefault();run().catch(error)};input.oninput=()=>run().catch(error);surface.append(f,output);await run();
  } else if(view.kind==="curve"||view.kind==="mesh"||view.kind==="rig"){
    const c=el("canvas");c.width=900;c.height=460;c.setAttribute("aria-label",view.title);surface.append(c);
    let seq=0;const controls={...view.inputs};
    const render=async()=>{const n=++seq,r=view.kind==="rig"?{result:await rpc("pose",{address:view.rig,tick:controls.tick})}:await rpc(view.kind==="mesh"?"run":"preview",{entry:view.entry,inputs:controls});if(epoch!==generation||seq!==n)return;frame=r;draw(c,r.result)};
    for(const p of view.controls||[]){const l=el("label",p.name),input=el("input");input.type="range";input.min=p.min;input.max=p.max;input.value=controls[p.name];const out=el("output",input.value);l.append(input,out);surface.append(l);input.onchange=()=>{controls[p.name]=Number(input.value);out.textContent=input.value;render().catch(error)}}
    if(view.timeline){
      by("play").hidden=false;by("time").hidden=false;const t=by("tick");t.max=view.timeline.max;t.value=controls[view.timeline.name];by("clock").textContent=t.value;
      const change=async()=>{controls[view.timeline.name]=Number(t.value);by("clock").textContent=t.value;await render()};
      t.oninput=()=>change().catch(error);
      by("play").onclick=()=>{if(timer){stop();return}by("play").textContent="Pause";let busy=false;timer=setInterval(async()=>{if(busy)return;busy=true;t.value=(Number(t.value)+1)%(Number(t.max)+1);try{await change()}catch(e){stop();error(e)}finally{busy=false}},90)};
    }
    let previous;c.onpointerdown=e=>{c.setPointerCapture(e.pointerId);previous=[e.clientX,e.clientY]};c.onpointerup=()=>previous=null;
    c.onpointermove=e=>{if(previous&&frame?.result?.vertices){angle+=(e.clientX-previous[0])*.012;tilt+=(e.clientY-previous[1])*.012;previous=[e.clientX,e.clientY];draw(c,frame.result)}};
    if(view.kind==="mesh"){const b=action("Construct surface",render);surface.prepend(b)}else await render();
  } else if(view.kind==="layers"){
    const c=el("canvas");c.width=768;c.height=336;surface.append(c);
    const scene=await Promise.all(view.layers.map(async id=>({id,object:await rpc("inspect",{address:id})})));
    if(epoch!==generation)return;
    const ctx=c.getContext("2d"),[w,h]=view.extent;
    const paint=()=>{ctx.fillStyle="#111917";ctx.fillRect(0,0,c.width,c.height);
      for(const layer of scene){const shape=layer.object.value;ctx.strokeStyle=shape.color;ctx.fillStyle=shape.color;ctx.lineWidth=3;ctx.beginPath();
        shape.points.forEach(([x,y],i)=>i?ctx.lineTo(x*c.width/w,y*c.height/h):ctx.moveTo(x*c.width/w,y*c.height/h));ctx.stroke();
        for(const [x,y] of shape.points){ctx.beginPath();ctx.arc(x*c.width/w,y*c.height/h,5,0,Math.PI*2);ctx.fill()}}};
    paint();let selection;
    const xy=e=>{const rect=c.getBoundingClientRect();return [Math.round((e.clientX-rect.left)*w/rect.width),Math.round((e.clientY-rect.top)*h/rect.height)]};
    c.onpointerdown=e=>{selection=null;const [x,y]=xy(e);let dist=12;
      for(const layer of scene)layer.object.value.points.forEach(([px,py],index)=>{const d=Math.hypot(x-px,y-py);if(d<dist){dist=d;selection={layer,index}}});
      if(selection){c.setPointerCapture(e.pointerId);by("status").textContent=selection.layer.id+" · vertex "+selection.index}};
    const editable=()=>selection&&cap.edit&&selection.layer.object.authority==="editable"&&selection.layer.id.startsWith(cap.root+"/");
    c.onpointermove=e=>{if(editable()){const [x,y]=xy(e);selection.layer.object.value.points[selection.index]=[Math.max(0,Math.min(w,x)),Math.max(0,Math.min(h,y))];paint()}};
    c.onpointerup=async()=>{const active=selection;const canSave=editable();selection=null;if(!canSave)return;
      try{const r=await rpc("edit",{id:active.layer.object.id,expected:packages[cap.root].revision,value:active.layer.object.value});
        packages[cap.root].revision=r.revision;by("status").textContent=active.layer.id+" saved";}catch(e){await load(address);error(e)}};
  } else if(view.kind==="lattice"){
    const c=el("canvas");c.width=768;c.height=384;surface.append(c);
    const ctx=c.getContext("2d"),t=by("tick");let ticket=0;
    by("play").hidden=false;by("time").hidden=false;t.max=view.maxTicks;t.value=12;
    const render=async()=>{const n=++ticket;const trace=await rpc("simulate",{address:view.system,ticks:Number(t.value),history:true});
      if(n!==ticket||epoch!==generation)return;frame=trace;by("clock").textContent=t.value;ctx.fillStyle="#101a16";ctx.fillRect(0,0,c.width,c.height);
      trace.history.forEach((row,j)=>row.forEach((active,i)=>{if(active){ctx.fillStyle="#b0dbab";
        ctx.fillRect(i*c.width/row.length,j*c.height/(view.maxTicks+1),c.width/row.length-1,c.height/(view.maxTicks+1)-1)}}))};
    t.oninput=()=>render().catch(error);by("play").onclick=()=>{if(timer){stop();return}by("play").textContent="Pause";let busy=false;
      timer=setInterval(async()=>{if(busy)return;busy=true;t.value=(Number(t.value)+1)%(view.maxTicks+1);try{await render()}catch(e){error(e);stop()}finally{busy=false}},150)};await render();
  } else if(view.kind==="media"){
    const nodes=[];
    for(const item of view.items){const n=el(item.mime.startsWith("image/")?"img":item.mime.startsWith("audio/")?"audio":"video");
      n.src="/media?"+new URLSearchParams({...item,token});n.controls=true;n.alt=view.title;n.preload="metadata";nodes.push(n);surface.append(n)}
    if(nodes.length>1){const media=nodes.filter(n=>n instanceof HTMLMediaElement);if(media.length>1){
      surface.append(action("Play together",async()=>{for(const n of media)n.currentTime=0;await Promise.all(media.map(n=>n.play()))}));
      media[0].ontimeupdate=()=>{for(const n of media.slice(1))if(Math.abs(n.currentTime-media[0].currentTime)>.18)n.currentTime=media[0].currentTime};}}
  } else {surface.append(el("p","E_MATERIALIZATION · "+view.kind))}
}
function menu(){
  const q=by("filter").value.toLowerCase();by("objects").replaceChildren();
  for(const row of rows.filter(r=>r.address.toLowerCase().includes(q))){
    const b=action(row.address,()=>select(row.address));b.setAttribute("aria-current",String(address===row.address));by("objects").append(b)}
}
async function select(id){
  const epoch=++generation;stop();frame=null;const o=await rpc("inspect",{address:id});if(epoch!==generation)return;
  address=id;object=o;menu();by("status").textContent="";by("surface").replaceChildren();by("edit").replaceChildren();
  by("play").hidden=true;by("time").hidden=true;by("package").textContent=id+"  /  "+o.type;
  by("title").textContent=o.value?.title??id.split("/")[1];by("description").textContent=o.value?.description??"";
  by("inspect").textContent=JSON.stringify(o,null,2);by("inspector").open=false;
  if(o.type==="core:representation")await renderView(o.value,epoch);
  else if(o.type.startsWith("theory:")){const result=await rpc("proof",{address:id});if(epoch===generation)by("surface").append(el("pre",JSON.stringify(result,null,2)))}
  else if(o.type==="core:operator" && packages[id.split("/")[0]].manifest.entrypoints.includes(o.id)){
    const form=el("div");form.className="form";const args={};for(const [k,t] of Object.entries(o.value.inputs)){const l=el("label",k+" · "+t),i=el("input");i.value=t==="int"?"0":t==="bool"?"false":t==="string"?'""':"{}";l.append(i);form.append(l);args[k]=i}
    const result=el("pre");form.append(action("Execute",async()=>{const inputs=Object.fromEntries(Object.entries(args).map(([k,i])=>[k,JSON.parse(i.value)]));frame=await rpc("run",{entry:id,inputs});result.textContent=JSON.stringify(frame,null,2)}),result);by("surface").append(form)
  } else by("surface").append(el("pre",JSON.stringify(o.value,null,2)));
  if(epoch!==generation)return;by("surface").append(graph());
  if(cap.edit&&o.authority==="editable"&&id.startsWith(cap.root+"/")){
    const area=el("textarea");area.value=JSON.stringify(o.value,null,2);area.setAttribute("aria-label","Object value");
    by("edit").append(area,action("Save revision",async()=>{await rpc("edit",{id:o.id,expected:packages[cap.root].revision,value:JSON.parse(area.value)});await load(id)}))}
}
async function load(id){
  [cap,packages,rows]=await Promise.all([rpc("capabilities"),rpc("packages"),rpc("query")]);by("profile").textContent=packages[cap.root].manifest.profile;
  const target=id??packages[cap.root].manifest.metadata.studio?.home??rows[0]?.address;if(target)await select(target);else by("title").textContent=cap.root;
}
by("filter").oninput=menu;
by("export").onclick=()=>{if(!object)return;const data=frame??object,url=URL.createObjectURL(new Blob([JSON.stringify(data,null,2)],{type:"application/json"})),a=el("a");a.href=url;a.download=object.id+".json";a.click();setTimeout(()=>URL.revokeObjectURL(url),500)};
function openSelection(mode){
  const picker=by("file");picker.value="";
  picker.onchange=async()=>{if(!picker.files.length)return;try{
    const reply=await fetch(mode,{method:"POST",headers:{"X-Asterion":token},body:picker.files[0]});
    const message=await reply.json();if(!message.ok)throw Error(message.message);await load();
  }catch(e){error(e)}};picker.click();
}
by("open").onclick=()=>openSelection("/open");by("link").onclick=()=>openSelection("/link");
by("relations").onclick=()=>{
  stop();generation++;const surface=by("surface");surface.replaceChildren();
  by("title").textContent="Relationships";by("description").textContent=address??"";
  const edges=[];for(const row of rows)for(const r of row.refs)if(row.address===address||r.target===address)edges.push([row.address,r.relation,r.target]);
  if(!edges.length){surface.append(el("p","No declared relationships."));return}
  const svgNS="http://www.w3.org/2000/svg",h=edges.length*65+20,svg=document.createElementNS(svgNS,"svg");
  svg.setAttribute("viewBox","0 0 760 "+h);svg.setAttribute("aria-label","Object relationships");
  const add=(t,attrs,text)=>{const n=document.createElementNS(svgNS,t);for(const [k,v] of Object.entries(attrs))n.setAttribute(k,v);if(text)n.textContent=text;svg.append(n);return n};
  edges.forEach(([a,rel,b],i)=>{const y=35+65*i;add("line",{x1:160,x2:600,y1:y,y2:y,stroke:"#688879"});add("text",{x:380,y:y-8,fill:"#c3cec1","text-anchor":"middle"},rel);
    for(const [x,id] of [[120,a],[640,b]]){add("rect",{x:x-116,y:y-20,width:232,height:40,rx:9,fill:"#26392f"});const n=add("text",{x,y:y+5,fill:"#d8e6d3","text-anchor":"middle",tabindex:0,role:"button"},id);n.onclick=()=>select(id).catch(error);n.onkeydown=e=>{if(e.key==="Enter")n.onclick()}}});
  surface.append(svg);
};
by("revisions").onclick=async()=>{try{stop();generation++;const list=await rpc("history"),current=packages[cap.root].revision;
  by("title").textContent="Revision comparison";by("description").textContent=cap.root;const surface=by("surface");surface.replaceChildren();
  const select=el("select");for(const hash of list){const opt=el("option",hash.slice(0,16));opt.value=hash;select.append(opt)}const out=el("pre");
  const compare=async()=>{out.textContent=JSON.stringify(await rpc("compare",{before:select.value,after:current}),null,2)};
  select.onchange=()=>compare().catch(error);surface.append(select,out);await compare();
}catch(e){error(e)}};
load().catch(error);
