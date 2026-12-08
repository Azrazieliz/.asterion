//! Typed authored E04 material factors. Native rendering applies sampled
//! state to its disposable materials, never replacing an original catalog row.
use super::*;

#[derive(Clone,Copy,PartialEq,Eq,PartialOrd,Ord)]
enum Property{Color,Emissive,Opacity}
impl Property{
    fn parse(value:&Value)->Result<Self>{match value.as_str(){
        Some("base-color-linear-rgb")=>Ok(Self::Color),Some("emissive-linear-rgb")=>Ok(Self::Emissive),
        Some("blend-opacity")=>Ok(Self::Opacity),_=>Err("E_UNSUPPORTED: typed native material property".into()),
    }}
    fn width(self)->usize{if self==Self::Opacity{1}else{3}}
    fn admitted(self,material:&Material)->bool{match self{
        Self::Opacity=>material.blend&&material.mask.is_none(),Self::Emissive=>!material.unlit,Self::Color=>true,
    }}
    fn value(self,material:&Material,k:usize)->f32{match self{
        Self::Color=>material.base[k],Self::Emissive=>material.emissive[k],Self::Opacity=>material.base[3],
    }}
    fn write(self,material:&mut Material,k:usize,value:f32){match self{
        Self::Color=>material.base[k]=value,Self::Emissive=>material.emissive[k]=value,Self::Opacity=>material.base[3]=value,
    }}
}
#[derive(Clone)]
struct Channel{material:usize,property:Property,smooth:bool,values:Vec<[f64;3]>}
#[derive(Clone)]
pub(super) struct Track{times:Vec<f64>,channels:Vec<Channel>}
fn keys(value:&Value,expected:&[&str])->bool{
    value.as_object().is_some_and(|o|o.len()==expected.len()&&expected.iter().all(|k|o.contains_key(*k)))
}
fn rows(value:&Value)->Result<&[Value]>{
    if !keys(value,&["schema","times","channels"])||value["schema"]!="asterion.native-material-timeline/1"{
        return Err("E_TYPE: typed native material timeline".into());
    }
    value["channels"].as_array().filter(|v|!v.is_empty()).map(Vec::as_slice).ok_or_else(||"E_TYPE: nonempty native material channels".into())
}
fn channel(row:&Value)->Result<(Property,bool,&[Value])>{
    if !keys(row,&["component","material","property","interpolation","values"]){
        return Err("E_TYPE: exact native material channel fields".into());
    }
    let kind=Property::parse(&row["property"])?;
    let smooth=match row["interpolation"].as_str(){
        Some("linear")=>false,Some("smooth-c1")=>true,_=>return Err("E_UNSUPPORTED: continuous native material interpolation".into()),
    };
    Ok((kind,smooth,row["values"].as_array().map(Vec::as_slice).ok_or("E_TYPE: explicit material keys")?))
}
fn real(value:&Value,property:Property)->Result<f64>{
    let maximum=if property==Property::Emissive{f64::from(f32::MAX)}else{1.};
    value.as_f64().filter(|v|v.is_finite()&&(0.0..=maximum).contains(v))
        .ok_or_else(||"E_RANGE: native linear color, radiance or opacity factor".into())
}
fn parsed(value:&Value,property:Property)->Result<[f64;3]>{
    let values=value.as_array().filter(|v|v.len()==property.width()).ok_or("E_SHAPE: typed material key extent")?;
    let mut result=[0.;3];for (i,v) in values.iter().enumerate(){result[i]=real(v,property)?;}Ok(result)
}

fn source_instance<'a>(row:&Value,parts:&[&'a Value],admit:&dyn Fn(u64)->Result<()>)->Result<(usize,&'a Value,usize)>{
    let name=row["component"].as_str().filter(|s|!s.is_empty()).ok_or("E_BINDING: native material component ID")?;
    let material=usize::try_from(row["material"].as_u64().ok_or("E_BINDING: owned material catalog index")?)?;
    let mut found=None;
    for (index,part) in parts.iter().copied().enumerate(){
        admit((name.len()as u64).saturating_add(32))?;
        if part["id"]==name&&found.replace((index,part,material)).is_some(){
            return Err("E_BINDING: ambiguous native material component ID".into());
        }
    }
    found.ok_or_else(||"E_BINDING: native material component is not an actual instance".into())
}

impl Track{
    pub(super) fn load(value:&Value,times:&[f64],exact_times:&Value,end:f64,parts:&[&Value],instances:&[Instance],materials:&[Material],
        bytes:&mut usize,limit:usize,admit:&dyn Fn(u64)->Result<()>)->Result<Self>{
        if times.len()<2||times.last().copied()!=Some(end){return Err("E_CLOCK: continuous material state needs complete native timeline clock".into());}
        let definitions=rows(value)?;
        let authored=value["times"].as_array().filter(|v|v.len()==times.len()).ok_or("E_CLOCK: exact material key clock length")?;
        let timeline=exact_times.as_array().filter(|v|v.len()==times.len()).ok_or("E_CLOCK: exact native clip clock length")?;
        for (supplied,retained) in authored.iter().zip(timeline){
            admit(128)?;
            let (a,b)=ratio(supplied)?;let (n,d)=ratio(retained)?;
            if a*d!=b*n{return Err("E_CLOCK: authored material clock disagrees with actual native retained key".into());}
        }
        let retained=times.len().checked_mul(8).and_then(|n|n.checked_add(192)).and_then(|n|n.checked_add(definitions.len()
            .checked_mul(times.len().checked_mul(std::mem::size_of::<[f64;3]>())?.checked_add(192)?)?)).ok_or("E_LIMIT: retained material timeline memory")?;
        *bytes=bytes.checked_add(retained).filter(|n|*n<=limit).ok_or("E_RESOURCE_EXHAUSTED: complete material timeline allocation")?;
        admit((times.len()as u64).checked_mul(8).ok_or("E_LIMIT: material clock copy work")?)?;
        let mut clock=Vec::new();clock.try_reserve_exact(times.len())?;clock.extend_from_slice(times);
        let mut channels=Vec::new();channels.try_reserve_exact(definitions.len())?;
        let mut uses=BTreeSet::new();
        for row in definitions{
            let (property,smooth,values)=channel(row)?;
            let (index,part,wanted)=source_instance(row,parts,admit)?;
            let instance=instances.get(index).ok_or("E_BINDING: actual native material instance")?;
            let mut slot=None;
            let source_faces=part["faceMaterials"].as_array();
            for face in 0..instance.geometry.triangles.len(){
                admit(20)?;
                let catalog=source_faces.map_or(&part["material"],|v|&v[face]).as_u64();
                if catalog!=Some(wanted as u64){continue;}
                let actual=instance.face_material(face);
                if slot.replace(actual).is_some_and(|prior|prior!=actual){return Err("E_BINDING: source material incidence has divergent actual slots".into());}
            }
            let material=slot.ok_or("E_BINDING: native material track must target an active, indexed material on its own component")?;
            if !materials.get(material).is_some_and(|base|property.admitted(base)){
                return Err("E_UNSUPPORTED: opacity requires actual BLEND; emissive requires applicable lit shading".into());
            }
            if !uses.insert((material,property)){return Err("E_CONFLICT: more than one owned material track controls a factor".into());}
            if values.len()!=times.len(){return Err("E_CLOCK: material keys must fill the actual shared timeline exactly".into());}
            let mut decoded=Vec::new();decoded.try_reserve_exact(values.len())?;
            for key in values{admit(80)?;decoded.push(parsed(key,property)?);}
            channels.push(Channel{material,property,smooth,values:decoded});
        }
        Ok(Self{times:clock,channels})
    }
    pub(super) fn len(&self)->usize{self.channels.len()}
    pub(super) fn resident(&self,memory:&mut RetainedScene)->Result<()>{
        memory.vec(&self.times)?;memory.vec(&self.channels)?;
        for channel in &self.channels{memory.vec(&channel.values)?;}Ok(())
    }
    pub(super) fn apply(&self,time:f64,material:&mut [Material],admit:&dyn Fn(u64)->Result<()>)->Result<()>{
        admit(u64::from(usize::BITS-self.times.len().leading_zeros())*16)?;
        let index=self.times.partition_point(|key|*key<=time).saturating_sub(1);
        let later=(index+1).min(self.times.len()-1);
        let u=if later==index{0.}else{((time-self.times[index])/(self.times[later]-self.times[index])).clamp(0.,1.)};
        for ch in &self.channels{
            admit(128)?;
            let slot=material.get_mut(ch.material).ok_or("E_BINDING: sampled material slot")?;
            let v=1.-u;
            let to=if ch.smooth{u*u*(3.-2.*u)}else{u};
            let from=if ch.smooth{v*v*(3.-2.*v)}else{v};
            for k in 0..ch.property.width(){
                let a=ch.values[index][k];let z=ch.values[later][k];
                let value=if u==0.{a}else if u==1.{z}else{(from*a+to*z).clamp(a.min(z),a.max(z))};
                ch.property.write(slot,k,value as f32);
            }
        }
        Ok(())
    }
}

fn ratio(value:&Value)->Result<(u128,u128)>{
    if !keys(value,&["numerator","denominator"]){return Err("E_CLOCK: exact material key requires rational fields".into());}
    let n=value["numerator"].as_u64().ok_or("E_CLOCK: raw material timeline numerator")?;
    let d=value["denominator"].as_u64().filter(|d|*d>0).ok_or("E_CLOCK: raw material timeline denominator")?;
    Ok((u128::from(n),u128::from(d)))
}
fn seconds(value:&Value)->Result<f64>{
    let (n,d)=ratio(value)?;Ok(n as f64/d as f64)
}
/// Read actual posed renderer materials back against independent raw
/// Bernstein evaluation and complete active face incidence, including hidden
/// faces. This does not claim that a camera's final pixels expose each factor.
pub(super) fn observe(native:&Value,base:&Asset,posed:&Asset,view:&NativeView,b:&mut crate::owned_inference::Budget,c:&AtomicBool)->Result<Value>{
    let timeline=&native["timeline"];
    let definitions=rows(&timeline["materialChannels"])?;
    let times=timeline["times"].as_array().filter(|v|v.len()>=2).ok_or("E_CLOCK: actual material clocks")?;
    let authored=timeline["materialChannels"]["times"].as_array().filter(|v|v.len()==times.len()).ok_or("E_CLOCK: actual authored material clocks")?;
    if view.animation!=Some(0){return Err("E_BINDING: independent observation must name the actual native material clip".into());}
    let first=seconds(&times[0])?;let final_time=seconds(&timeline["duration"])?;
    let time=if view.loop_animation{first+(view.time-first).rem_euclid(final_time-first)}else{view.time.clamp(first,final_time)};
    let(mut cell,mut hi)=(0,times.len());
    while cell+1<hi{
        let mid=cell+(hi-cell)/2;b.charge(32,c)?;
        if seconds(&times[mid])?<=time{cell=mid;}else{hi=mid;}
    }
    let end=(cell+1).min(times.len()-1);
    for i in [0,cell,end,times.len()-1]{
        let (a,b)=ratio(&authored[i])?;let (n,d)=ratio(&times[i])?;
        if a*d!=b*n{return Err("E_CLOCK: material observation lost its exact authored clock".into());}
    }
    let u=if end==cell{0.}else{((time-seconds(&times[cell])?)/(seconds(&times[end])?-seconds(&times[cell])?)).clamp(0.,1.)};
    let bindings=native["parts"].as_array().or_else(||native["components"].as_array()).ok_or("E_BINDING: actual material observation parts")?;
    b.reserve((definitions.len()as u64).checked_mul(2048).and_then(|n|n.checked_add(8192)).ok_or("E_LIMIT: material observer receipt")?)?;
    let mut result=Vec::new();result.try_reserve_exact(definitions.len())?;
    let mut slots=BTreeMap::<(usize,Property),()>::new();
    let mut seam=true;
    for raw in definitions{
        let (property,smooth,values)=channel(raw)?;
        if values.len()!=times.len(){return Err("E_CLOCK: independent material key coverage".into());}
        let name=raw["component"].as_str().ok_or("E_BINDING: independent material component identity")?;
        let source=raw["material"].as_u64().ok_or("E_BINDING: independent source material identity")?;
        let mut active=None;
        for (index,part) in bindings.iter().enumerate(){
            b.charge((name.len()as u64).saturating_add(32),c)?;
            if part["id"]==name&&active.replace((index,part)).is_some(){
                return Err("E_BINDING: independent material instance ambiguity".into());
            }
        }
        let (index,part)=active.ok_or("E_BINDING: independent material instance is absent")?;
        let old=base.instances.get(index).ok_or("E_BINDING: actual base instance")?;
        let new=posed.instances.get(index).filter(|v|v.node==old.node&&v.primitive==old.primitive)
            .ok_or("E_BINDING: actual posed material instance")?;
        let last=values.len()-1;
        let (a,z)=(parsed(&values[cell],property)?,parsed(&values[end],property)?);
        let (initial,terminal)=(parsed(&values[0],property)?,parsed(&values[last],property)?);
        // Cubics have repeated endpoint controls. For linear clips this
        // narrow independent C1 proof requires actual zero edge tangents.
        let closed=initial==terminal&&(smooth||(parsed(&values[1],property)?==initial&&parsed(&values[last-1],property)?==terminal));
        seam&=closed;
        let v=1.-u;
        let before=if smooth{v*v*v+3.*u*v*v}else{v};
        let after=if smooth{u*u*u+3.*v*u*u}else{u};
        let expected:[f64;3]=std::array::from_fn(|k|if cell==end||u==0.{a[k]}else{before*a[k]+after*z[k]});
        let mut actual=[0.;3];let mut matched=0usize;let mut target=None;
        let faces=part.get("faceMaterials").and_then(Value::as_array);
        for face in 0..old.geometry.triangles.len(){
            b.charge(160,c)?;
            if new.face_material(face)!=old.face_material(face){return Err("E_BINDING: posed material changed face assignment".into());}
            let catalog=faces.map_or(&part["material"],|v|&v[face]).as_u64();
            if catalog!=Some(source){continue;}
            let used=new.face_material(face);
            if target.replace(used).is_some_and(|first|first!=used){return Err("E_BINDING: independent material slot divergence".into());}
            let material=posed.materials.get(used).filter(|x|property.admitted(x)).ok_or("E_BINDING: actual shaded material slot")?;
            for k in 0..property.width(){
                let factor=property.value(material,k);actual[k]=factor;
                let tolerance=expected[k].abs()*f64::from(f32::EPSILON)*2.+f64::from(f32::from_bits(1));
                if !factor.is_finite()||(f64::from(factor)-expected[k]).abs()>tolerance
                    ||(u==0.&&factor.to_bits()!=(a[k] as f32).to_bits()){
                    return Err("E_BINDING: actual renderer material factor differs from independent authored curve".into());
                }
            }
            matched+=1;
        }
        let used=target.ok_or("E_BINDING: independent material observer has no actual shaded face incidence")?;
        if slots.insert((used,property),()).is_some(){return Err("E_BINDING: independent material observer duplicate target".into());}
        b.reserve((name.len()as u64).saturating_mul(2))?;
        result.push(json!({"component":name,"sourceMaterial":source,"property":raw["property"],"sampledActual":&actual[..property.width()],
            "posedFaces":matched,"closedValueAndDerivative":closed}));
    }
    for (i,(old,new)) in base.materials.iter().zip(&posed.materials).enumerate(){
        for property in [Property::Color,Property::Emissive,Property::Opacity]{
            b.charge(32,c)?;
            if !slots.contains_key(&(i,property))&&(0..property.width()).any(|k|property.value(old,k).to_bits()!=property.value(new,k).to_bits()){
                return Err("E_BINDING: unaffected renderer material factor drifted".into());
            }
        }
    }
    if base.materials.len()!=posed.materials.len(){return Err("E_BINDING: posed material slot count changed".into());}
    Ok(json!({"state":"observed-agreement","sampleSeconds":time,"clockCell":[&times[cell],&times[end]],"channels":result,
        "closedValueAndDerivative":seam,"scope":"actual-posed-renderer-material-factors-and-unchanged-off-track-factors",
        "renderedVisibilityEveryFactorProved":false}))
}
