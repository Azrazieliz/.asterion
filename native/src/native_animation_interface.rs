//! E04 contextual presentation of the actual retained frame/region correction.
//! The producer owns the proposal and exact splice. This adapter cannot
//! manufacture a correction contract or silently replace a Motion-bound result.
use super::*;

struct AnimationScope<'a>{
    record:&'a Value,
    state:&'a Value,
    construction:&'a str,
    resource:&'a str,
    extent:[usize;5],
    duration:operative::contracts::Rational,
    format:&'a str,
}

fn animation_extent(state:&Value)->Result<[usize;5]>{
    let axes=state["media"]["shape"].as_array().filter(|v|v.len()==5).ok_or("E_TYPE: actual NCTHW animation")?;
    let mut shape=[0usize;5];
    for(i,n)in axes.iter().enumerate(){shape[i]=usize::try_from(n.as_u64().filter(|n|*n>0).ok_or("E_TYPE: positive animation extent")?)?;}
    if shape[0]!=1||!matches!(shape[1],1|3|4){return Err("E_TYPE: retained animation channels".into());}
    let count=shape.iter().try_fold(1usize,|a,n|a.checked_mul(*n).ok_or("E_LIMIT: retained animation extent"))?;
    if state["media"]["values"].as_array().is_none_or(|rows|rows.len()!=count){return Err("E_INTEGRITY: retained animation samples".into());}
    Ok(shape)
}
fn uniform_clock(state:&Value,frames:usize,b:&mut Budget<'_>)->Result<operative::contracts::Rational>{
    let rows=state["durations"].as_array().filter(|rows|rows.len()==frames).ok_or("E_INTEGRITY: actual animation clock")?;
    let tick:operative::contracts::Rational=serde_json::from_value(rows[0].clone())?;
    tick.validate()?;
    if tick.numerator<=0{return Err("E_RANGE: positive animation duration".into());}
    for row in rows{b.charge(1,0)?;if row!=&rows[0]{return Err("E_CAPABILITY: this producer requires the original uniform exact clock".into());}}
    let n=tick.numerator.checked_mul(i64::try_from(frames)?).ok_or("E_LIMIT: actual animation duration")?;
    operative::contracts::Rational::new(n,tick.denominator)
}
fn correction_rect(value:&Value,width:usize,height:usize)->Result<[usize;4]>{
    let rows=value.as_array().filter(|rows|rows.len()==4).ok_or("E_TYPE: selected native half-open pixel rectangle")?;
    let mut rect=[0usize;4];
    for(i,v)in rows.iter().enumerate(){rect[i]=usize::try_from(v.as_u64().ok_or("E_TYPE: exact native pixel boundary")?)?;}
    if rect[0]>=rect[2]||rect[1]>=rect[3]||rect[2]>width||rect[3]>height{return Err("E_RANGE: selected native pixel rectangle".into());}
    Ok(rect)
}
fn animation_preview(scope:&AnimationScope<'_>,frame:usize,edge:usize,b:&mut Budget<'_>)->Result<Value>{
    let [_,channels,frames,height,width]=scope.extent;
    if frame>=frames||edge==0||edge>256{return Err("E_RANGE: selected frame or preview viewport".into());}
    let largest=width.max(height);
    let pw=if largest<=edge{width}else{width.checked_mul(edge).ok_or("E_LIMIT: preview extent")?.div_ceil(largest).max(1)};
    let ph=if largest<=edge{height}else{height.checked_mul(edge).ok_or("E_LIMIT: preview extent")?.div_ceil(largest).max(1)};
    let pixels=pw.checked_mul(ph).ok_or("E_LIMIT: preview pixels")?;
    let bytes=(pixels as u64).checked_mul(96).and_then(|n|n.checked_add(65536)).ok_or("E_LIMIT: animation preview storage")?;
    if bytes>b.limits.memory_bytes/4{return Err("E_RESOURCE_EXHAUSTED: selected frame preview".into());}
    let values=scope.state["media"]["values"].as_array().ok_or("E_INTEGRITY: retained samples")?;
    let mut rgba=Vec::<u32>::new();rgba.try_reserve_exact(pixels)?;
    // The enrolled producer's actual signed-unit NCTHW codec was checked
    // before entering this bounded nearest-sample presentation. This is a
    // native sample preview, not a replacement conventional export.
    for y in 0..ph{b.charge(pw as u64*4,0)?;b.check()?;
        let sy=y*height/ph;
        for x in 0..pw{
            let sx=x*width/pw;
            let sample=|channel:usize|->Result<u32>{
                if channel==3&&channels<4{return Ok(255);}
                let ch=if channels==1{0}else{channel};
                let index=((ch*frames+frame)*height+sy)*width+sx;
                let v=values[index].as_f64().filter(|v|v.is_finite()).ok_or("E_TYPE: finite retained image sample")?;
                Ok(((v.clamp(-1.,1.)+1.)*127.5).round()as u32)
            };
            rgba.push((sample(3)?<<24)|(sample(0)?<<16)|(sample(1)?<<8)|sample(2)?);
        }
    }
    Ok(json!({"frame":frame,"width":pw,"height":ph,"sourceExtent":[width,height],"argb":rgba,
        "projection":"nearest-native-signed-unit-samples","conventionalExport":false}))
}
impl NativeSession{
    fn animation_scope<'a>(&'a self,id:&str,b:&mut Budget<'_>,cancel:&Arc<AtomicBool>)->Result<Option<AnimationScope<'a>>>{
        let Some(record)=self.generated.get(id)else{return Ok(None);};
        let native=&record["payload"];
        if record["type"]!="media:animation"||native["role"]!="executable.results"||native["native2D"]!=true{return Ok(None);}
        let construction=operative::field(native,"construction")?;
        let resource=operative::field(native,"resource")?;
        let actual=self.generated.get(construction).ok_or("E_INCOMPLETE: actual retained animation construction")?;
        let retained=&actual["payload"];
        let state=&retained["animationSourceState"];
        if actual["type"]!="owned:E04-construction"||retained["profile"]!="E04"||
            retained["revision"]!=self.source.revision()||state["schema"]!="asterion.native-animation-state/1"||state["motionBound"]!=false{return Ok(None);}
        let info=self.resource_info_bounded(resource,b)?;
        if !self.artifacts.contains_key(resource)||info["construction"]!=construction||info["mime"]!=native["mime"]{return Err("E_INTEGRITY: animation artifact construction pin".into());}
        for(identity,body)in [(id,native),(construction,retained),(resource,&info)]{
            self.retained_output_right(identity,body,"local")?;self.check_output_retention(&body["consumption"],"local",cancel)?;
        }
        let extent=animation_extent(state)?;
        if native["width"]!=extent[4]as u64||native["height"]!=extent[3]as u64||native["frameCount"]!=extent[2]as u64||
            native["durations"]!=state["durations"]{return Err("E_INTEGRITY: native animation presentation extent or clock".into());}
        let duration=uniform_clock(state,extent[2],b)?;
        let format=operative::field(retained,"exportFormat")?;
        // Confirm the numerical display domain against the actual signed
        // codec program of the producing closure rather than the MIME label.
        let codec=operative::field(&retained["ownedOperations"],"export")?;
        let codec=self.source.record("mechanisms",codec,b)?.ok_or("E_REFERENT: native animation codec mechanism")?;
        let program=operative::field(&codec["payload"],"program")?;
        let program=self.source.record("objects",program,b)?.ok_or("E_REFERENT: actual codec program")?;
        if program["payload"]["schema"]!="asterion.codec/1"||program["payload"]["layout"]!="NCTHW"||
            program["payload"]["sampleDomain"]!="signed-unit"{return Ok(None);}
        Ok(Some(AnimationScope{record:retained,state,construction,resource,extent,duration,format}))
    }

    pub(super) fn retained_animation_correction(&mut self,q:&Value,b:&mut Budget<'_>,cancel:Arc<AtomicBool>)->Result<Value>{
        if self.output_only||self.foreign_request(q)||q["hostView"]==true||q["outputView"]==true||
            q["namespace"]!=self.source.namespace()||q["revision"]!=self.source.revision(){return Err("E_PERMISSION: open the exact local Animation producer".into());}
        if self.source.reader.manifest().manifest.profile!=Some(Profile::Executable(4)){return Ok(json!({"available":false,"reason":"not-an-animation-producer"}));}
        let id=operative::field(q,"object")?;
        let Some(scope)=self.animation_scope(id,b,&cancel)?else{return Ok(json!({"available":false,"reason":"no-independent-retained-frame-correction-state"}));};
        let [_,_,frames,height,width]=scope.extent;
        let operation=operative::field(scope.state,"operation")?;
        let root=self.source.reader.manifest().manifest.exports.get("asterion.profile").ok_or("E_INCOMPLETE: producer profile")?;
        let root=self.source.record("objects",&root.object.to_string(),b)?.ok_or("E_INCOMPLETE: producer profile record")?;
        let mut choices=Vec::new();
        for object in root["payload"]["content"]["executable.production"].as_array().into_iter().flatten(){
            b.charge(1,0)?;
            let object=object.as_str().ok_or("E_TYPE: actual production object")?;
            let declaration=self.source.record("objects",object,b)?.ok_or("E_REFERENT: actual production interface")?;
            for(action,signed)in declaration["payload"]["actions"].as_object().into_iter().flatten(){
                if signed["operation"]!=operation||signed["taskOperation"].is_string(){continue;}
                let binding=json!({"namespace":self.source.namespace(),"revision":self.source.revision(),"object":object,"action":action});
                let(_,_,signed,mechanism,actual_operation)=self.ordinary_action_binding(&binding,b,&cancel)?;
                let contract:operative::contracts::Contract=serde_json::from_value(mechanism["payload"]["contract"].clone())?;
                if actual_operation!=operation||!contract.effects.is_empty()||
                    !["nativeAnimationCorrection","nativeInputs","nativeProtection","motionSources","duration","instruction","outputFormat","playback"].iter().all(|role|contract.inputs.contains_key(*role))||
                    signed["inputs"].as_object().is_some_and(|fields|["nativeAnimationCorrection","nativeInputs","nativeProtection","motionSources","duration","instruction","outputFormat","playback","nativeConstruction","nativeArtwork","seed"].iter().any(|role|fields.contains_key(*role))){continue;}
                choices.push(json!({"object":object,"action":action,"title":declaration["payload"]["title"],"execution":"single"}));
            }
        }
        if q["operation"]=="prepare"{
            let result=json!({"available":!choices.is_empty(),"namespace":self.source.namespace(),"revision":self.source.revision(),
                "object":id,"frameCount":frames,"width":width,"height":height,"duration":scope.duration,"choices":choices,
                "scope":"exact-native-frame-window-and-pixel-region","outputFormat":scope.format,"motionBound":false});
            b.output(&result)?;return Ok(result);
        }
        if choices.is_empty(){return Err("E_CAPABILITY: no actual compatible retained Animation correction action".into());}
        if q["operation"]=="preview"{
            let index=usize::try_from(q["frame"].as_u64().ok_or("E_TYPE: selected frame")?)?;
            let edge=usize::try_from(q["maxEdge"].as_u64().unwrap_or(192))?;
            let _retained=self.reserve_external((edge.min(256)as u64).pow(2)*96+65536)?;
            let mut result=animation_preview(&scope,index,edge,b)?;
            result["namespace"]=json!(self.source.namespace());result["revision"]=json!(self.source.revision());result["object"]=json!(id);
            b.output(&result)?;return Ok(result);
        }
        if q["operation"]!="invoke"{return Err("E_OPERATION: retained Animation correction".into());}
        if !self.compute{return Err("E_PERMISSION: native compute grant".into());}
        let choice=choices.iter().find(|row|row["object"]==q["productionObject"]&&row["action"]==q["action"]).ok_or("E_PERMISSION: selected action is not the actual producer")?;
        let first=usize::try_from(q["firstFrame"].as_u64().ok_or("E_TYPE: first selected frame")?)?;
        let end=usize::try_from(q["lastFrameExclusive"].as_u64().ok_or("E_TYPE: exclusive end frame")?)?;
        if first>=end||end>frames{return Err("E_RANGE: selected native frame interval".into());}
        let rect=correction_rect(&q["rect"],width,height)?;
        let instruction=operative::field(q,"instruction")?.trim();if instruction.is_empty(){return Err("E_TYPE: describe the precise correction".into());}
        let count=width.checked_mul(height).ok_or("E_LIMIT: selected animation mask")?;
        let bytes=(count as u64).checked_mul(128).and_then(|n|n.checked_add(65536)).ok_or("E_LIMIT: native animation mask memory")?;
        if bytes>b.limits.memory_bytes/4{return Err("E_RESOURCE_EXHAUSTED: complete native animation region mask".into());}
        let _memory=self.reserve_external(bytes)?;
        let mut mask=Vec::new();mask.try_reserve_exact(count)?;
        let earlier=scope.state["editable"].as_array();
        if earlier.is_some_and(|v|v.len()!=count)||(!scope.state["editable"].is_null()&&earlier.is_none()){
            return Err("E_INTEGRITY: retained editable mask extent".into());
        }
        let mut writable=0usize;
        for y in 0..height{b.charge(width as u64,0)?;b.check()?;
            for x in 0..width{
                let selected=x>=rect[0]&&x<rect[2]&&y>=rect[1]&&y<rect[3];
                let allowed=if let Some(row)=earlier{row[y*width+x].as_bool().ok_or("E_TYPE: retained editable pixel")?}else{true};
                if selected&&allowed{writable+=1;}mask.push(Value::Bool(selected&&allowed));
            }
        }
        if writable==0{return Err("E_RANGE: region contains no previously editable sample".into());}
        let source=json!({"namespace":self.source.namespace(),"revision":self.source.revision(),"object":scope.construction});
        let edit=json!({"schema":"asterion.animation-correction/1","source":source,"firstFrame":first,"lastFrameExclusive":end,
            "region":{"shape":[height,width],"values":mask}});
        let original=scope.record.pointer("/nativeConstruction/nativeConstruction").unwrap_or(&Value::Null);
        let original_bytes=crate::native_program::value_bytes(original,b.limits.memory_bytes,0)?.checked_mul(3).and_then(|n|n.checked_add(65536)).ok_or("E_LIMIT: retained animation context")?;
        let _context=self.reserve_external(original_bytes)?;
        let playback=operative::field(&scope.record["playback"],"requested")?;
        if !matches!(playback,"auto"|"once"|"repeat"){return Err("E_INTEGRITY: retained native playback policy".into());}
        let request=json!({"operation":"invoke","namespace":self.source.namespace(),"revision":self.source.revision(),"object":choice["object"],"action":choice["action"],
            "selection":{"namespace":self.source.namespace(),"revision":self.source.revision(),"object":id,"firstFrame":first,"lastFrameExclusive":end,"rect":rect},
            "inputs":{"instruction":instruction,"duration":scope.duration,"outputFormat":scope.format,"playback":playback,
                "nativeInputs":{},"nativeProtection":null,"nativeConstruction":original,"motionSources":[],"nativeAnimationCorrection":edit}});
        let provenance=json!({"source":id,"construction":scope.construction,"resource":scope.resource,"firstFrame":first,"lastFrameExclusive":end,"rect":rect,
            "preservation":"owned-exact-native-input-samples-outside-frame-window-and-region","motionBound":false,"canonicalPublication":false});
        let mut result=self.action_form(&request,b,cancel)?;
        result["correction"]=provenance;b.output(&result)?;Ok(result)
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn frame_region_is_half_open_and_bounded(){
        assert_eq!(correction_rect(&json!([1,2,7,8]),7,8).unwrap(),[1,2,7,8]);
        for bad in [json!([0,0,0,3]),json!([2,0,1,1]),json!([0,0,8,2]),json!([0,0,1.5,2]),json!([-1,0,2,2])]{assert!(correction_rect(&bad,7,8).is_err());}
    }
    #[test]fn native_animation_extent_requires_complete_tensor(){
        assert_eq!(animation_extent(&json!({"media":{"shape":[1,1,2,1,2],"values":[0,1,2,3]}})).unwrap(),[1,1,2,1,2]);
        assert!(animation_extent(&json!({"media":{"shape":[1,1,2,1,2],"values":[0,1]}})).is_err());
    }
}
