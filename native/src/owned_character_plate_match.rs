//! Candidate-only semantic binding for actual unseeded visible components.
//! Source image connectivity alone cannot name a feature. Each match also
//! needs mutual uniquely supported overlap with exact independently authored
//! and registered native geometry; ambiguous edge coverage is carried as
//! an interval, not snapped to the most convenient assignment.
use crate::{owned_inference::Budget,Result};
use serde_json::{json,Value};
use std::{cmp::Ordering,collections::BTreeSet,sync::atomic::AtomicBool};

const PPM:u128=1_000_000;
fn count(value:&Value)->Result<usize>{Ok(usize::try_from(value.as_u64().ok_or("E_TYPE: actual registered Character mask extent")?)?)}
fn rows(value:&Value)->Result<&[Value]>{Ok(value.as_array().ok_or("E_TYPE: actual registered Character rows")?.as_slice())}
#[derive(Clone,Copy)]struct Bound{lower:[u64;2],upper:[u64;2]}
fn clears_minimum([n,d]:[u64;2],minimum:u128)->bool{u128::from(n)*PPM>=u128::from(d)*minimum}
fn clears_rival([n,d]:[u64;2],[r,s]:[u64;2],margin:u128)->bool{
    let a=u128::from(n)*u128::from(s);let z=u128::from(r)*u128::from(d);
    a.checked_sub(z).and_then(|v|v.checked_mul(PPM)).zip(u128::from(d).checked_mul(u128::from(s)).and_then(|v|v.checked_mul(margin)))
        .is_some_and(|(x,y)|x>y)
}
type Point=[f64;2];
fn coordinate(value:&Value)->Result<Point>{
    let [x,y]=rows(value)? else{return Err("E_TYPE: actual calibrated pixel landmark".into());};
    let finite=|v:&Value|v.as_f64().filter(|v|v.is_finite()&&v.abs()<=1e8).ok_or("E_RANGE: finite actual calibrated pixel landmark");
    Ok([finite(x)?,finite(y)?])
}
fn positive(v:&Value)->Result<f64>{v.as_f64().filter(|v|v.is_finite()&&*v>0.).ok_or_else(||"E_TYPE: actual positive calibration bound".into())}
fn strkey(v:&Value)->Result<&str>{v.as_str().filter(|v|!v.is_empty()&&v.len()<=256).ok_or_else(||"E_EVIDENCE: exact registration landmark or provenance identity".into())}
fn inside_extent(point:Point,extent:Point)->bool{(0..2).all(|k|point[k]>=0.&&point[k]<=extent[k])}
#[derive(Clone,Copy)]struct Landmark{prototype:Point,target:Point,error:f64}
struct Calibration{scale:f64,offset:Point,held_hull:Vec<Point>,pad:usize,holdout:f64,fit:f64,uncertainty:f64}
impl Calibration{
    fn payload(&self,catalog:&Value)->Value{
        json!({"model":"positive uniform-scale and translation; no mirror, rotation, perspective or hidden resolution",
            "scale":self.scale,"offsetPixels":self.offset,"admittedHoldoutConvexHull":self.held_hull,"envelopePixels":self.uncertainty,
            "rasterUncertaintyPaddingPixels":self.pad,"maximumFittingResidualWithUncertainty":self.fit,
            "maximumHeldoutResidualWithUncertainty":self.holdout,"calibrationEvidence":catalog["geometricRegistration"]["calibrationEvidence"],
            "calibrationSource":catalog["calibrationHandle"],"prototypeFrame":catalog["geometricRegistration"]["prototypeFrame"],"targetFrame":catalog["frame"]})
    }
}
fn convex_hull(mut points:Vec<Point>,b:&mut Budget,c:&AtomicBool)->Result<Vec<Point>>{
    points.sort_by(|a,z|a[0].total_cmp(&z[0]).then_with(||a[1].total_cmp(&z[1])));
    points.dedup();
    let mut lower=Vec::new();let mut upper=Vec::new();
    for (input,output) in [(points.clone(),&mut lower),(points.into_iter().rev().collect::<Vec<_>>(),&mut upper)]{
        for point in input{
            while output.len()>=2{
                let end=output.len();
                if crate::native_geometry::orientation_2d([output[end-2],output[end-1],point],b,c)?==Ordering::Greater{break;}
                output.pop();
            }
            output.push(point);
        }
    }
    lower.pop();upper.pop();lower.extend(upper);Ok(lower)
}
fn spread(rows:&[Landmark],weighted:bool,b:&mut Budget,c:&AtomicBool)->Result<Option<(Point,Point,f64,f64,f64)>>{
    let weight=|row:&Landmark|if weighted{1./row.error.max(1e-6).powi(2)}else{1.};
    let mut proto=[0.;2];let mut target=[0.;2];let mut total=0.;
    for sample in rows{
        b.charge(32,c)?;let w=weight(sample);total+=w;
        for k in 0..2{proto[k]+=w*sample.prototype[k];target[k]+=w*sample.target[k];}
    }
    if !total.is_finite()||total<=0.{return Ok(None);}
    proto=proto.map(|v|v/total);target=target.map(|v|v/total);
    let(mut xx,mut xy,mut yy,mut covariance)=(0.,0.,0.,0.);
    for s in rows{
        b.charge(32,c)?;let w=weight(s)/total;
        let x=s.prototype[0]-proto[0];let y=s.prototype[1]-proto[1];
        xx+=w*x*x;xy+=w*x*y;yy+=w*y*y;
        covariance+=w*(x*(s.target[0]-target[0])+y*(s.target[1]-target[1]));
    }
    let trace=xx+yy;
    if !trace.is_finite()||trace<=1e-10||!covariance.is_finite(){return Ok(None);}
    Ok(Some((proto,target,trace,covariance,(xx*yy-xy*xy)/(trace*trace))))
}
fn calibrate(catalog:&Value,b:&mut Budget,c:&AtomicBool)->Result<Option<Calibration>>{
    let policy=&catalog["geometricRegistration"];let witness=&catalog["verifiedCalibration"];
    if policy["mode"]!="bounded-positive-scale-plus-translation"||witness["schema"]!="asterion.character-controlled-plate-landmarks/1"
        ||witness["measurementBasis"]!="independently-reviewed-visible-landmark-locations"
        ||witness["sampleConvention"]!="top-left-pixel-centres"
        ||policy["targetFrame"]!=catalog["frame"]||policy["targetExtent"]!=catalog["extent"]
        ||policy["form"]!=catalog["form"]||policy["prototypeDigest"]!=catalog["prototypeDigest"]
        ||witness["registration"]!=catalog["registration"]||witness["observationSourceSha256"]!=catalog["source"]
        ||witness["prototypeEvidence"]!=catalog["prototypeEvidence"]||witness["evidenceRoot"]!=policy["calibrationEvidence"]{
        return Err("E_BINDING: exact independent original Character calibration object".into());
    }
    for key in ["targetFrame","targetExtent","prototypeFrame","prototypeExtent","prototypeDigest","form"]{
        if witness[key]!=policy[key]{return Err("E_BINDING: calibration scope does not match enrolled frames".into());}
    }
    let proto=coordinate(&policy["prototypeExtent"])?;let target=coordinate(&policy["targetExtent"])?;
    if proto.iter().chain(&target).any(|v|*v<=0.){return Err("E_TYPE: actual two calibrated positive canvas extents".into());}
    let maximum=count(&policy["maximumLandmarks"])?;
    if !(6..=128).contains(&maximum){return Err("E_LIMIT: actual registration landmark grant".into());}
    let allowance=|partition:&str|->Result<BTreeSet<&str>>{
        let mut result=BTreeSet::new();
        for root in rows(&policy[partition])?{
            let root=strkey(root)?;
            if root==catalog["source"].as_str().unwrap_or("")||root==catalog["prototypeEvidence"].as_str().unwrap_or("")
                ||root==policy["calibrationEvidence"].as_str().unwrap_or("")||!result.insert(root){
                return Err("E_EVIDENCE: distinct exact independent landmark authorization roots".into());
            }
        }
        Ok(result)
    };
    let fit_scope=allowance("fitEvidence")?;let check_scope=allowance("heldoutEvidence")?;
    if fit_scope.is_empty()||check_scope.is_empty()||!fit_scope.is_disjoint(&check_scope){return Err("E_EVIDENCE: disjoint calibration evidence grants".into());}
    let mut used=BTreeSet::new();let mut coordinates=Vec::<Point>::new();
    let mut partitions=[Vec::<Landmark>::new(),Vec::new()];
    let mut work=[BTreeSet::new(),BTreeSet::new()];
    let mut lineages=[BTreeSet::new(),BTreeSet::new()];
    let mut total=0usize;
    for (i,key,scope) in [(0,"fit",&fit_scope),(1,"heldout",&check_scope)]{
        let actual=rows(&witness[key])?;
        total=total.checked_add(actual.len()).filter(|v|*v<=maximum).ok_or("E_LIMIT: actual total registration landmarks")?;
        for row in actual{
            b.charge(200,c)?;
            if row["state"]!="measured-visible"||!scope.contains(strkey(&row["evidenceRoot"])?)
                ||!used.insert(strkey(&row["landmark"])?){
                return Err("E_EVIDENCE: registration support is not distinct authorized visible landmarks".into());
            }
            let p=coordinate(&row["prototypePoint"])?;let q=coordinate(&row["observedPoint"])?;
            b.charge(u64::try_from(coordinates.len())?.checked_mul(4).ok_or("E_LIMIT: exact landmark coordinate replay")?,c)?;
            if !inside_extent(p,proto)||!inside_extent(q,target)||coordinates.contains(&p){
                return Err("E_EVIDENCE: measured calibration landmark outside its registered frame or repeated as holdout".into());
            }
            coordinates.push(p);
            let error=positive(&row["uncertaintyPixels"])?;
            if error>32.{return Err("E_EVIDENCE: landmark uncertainty exceeds the registered measurement domain".into());}
            let key=strkey(&row["sourceWork"])?;work[i].insert(key);
            let lineage=rows(&row["captureLineage"])?;
            if !(1..=16).contains(&lineage.len()){return Err("E_EVIDENCE: bounded exact calibration capture lineage".into());}
            for member in lineage{b.charge(16,c)?;lineages[i].insert(strkey(member)?);}
            partitions[i].push(Landmark{prototype:p,target:q,error});
        }
    }
    if !work[0].is_disjoint(&work[1])||!lineages[0].is_disjoint(&lineages[1])
        ||!work[0].is_disjoint(&lineages[1])||!work[1].is_disjoint(&lineages[0]){
        return Err("E_EVIDENCE: retained landmark work/capture reuse across fit and check".into());
    }
    if partitions.iter().any(|v|v.len()<3){return Ok(None);}
    let minimum_spread=positive(&policy["minimumNormalizedLandmarkSpread"])?;
    let Some((origin,destination,var,cov,fit_spread))=spread(&partitions[0],true,b,c)?else{return Ok(None);};
    let Some((_,_,_,_,check_spread))=spread(&partitions[1],false,b,c)?else{return Ok(None);};
    if fit_spread<minimum_spread||check_spread<minimum_spread{return Ok(None);}
    let scale=cov/var;
    if !(positive(&policy["minimumScale"])?..=positive(&policy["maximumScale"])?).contains(&scale){return Ok(None);}
    let offset=std::array::from_fn(|k|destination[k]-scale*origin[k]);
    let worst=|landmarks:&[Landmark],b:&mut Budget|->Result<f64>{
        let mut worst=0f64;
        for s in landmarks{
            b.charge(32,c)?;
            let residual=(0..2).map(|k|(s.prototype[k]*scale+offset[k]-s.target[k]).abs()).fold(0.,f64::max);
            worst=worst.max(residual+s.error+(1.+proto[0]+proto[1]+target[0]+target[1])*128.*f64::EPSILON);
        }
        Ok(worst)
    };
    let fit=worst(&partitions[0],b)?;let holdout=worst(&partitions[1],b)?;
    if fit>positive(&policy["maximumFitErrorPixels"])?||holdout>positive(&policy["maximumHeldoutErrorPixels"])?{return Ok(None);}
    let held_hull=convex_hull(partitions[1].iter().map(|x|x.prototype).collect(),b,c)?;
    if held_hull.len()<3{return Ok(None);}
    let displacement=fit.max(holdout);
    let padding=(displacement+(target[0]+target[1])*f64::from(f32::EPSILON)).ceil()as usize;
    let pad=padding.checked_add(1).ok_or("E_LIMIT: calibrated raster guard")?;
    if pad>count(&policy["maximumRasterPaddingPixels"])?{return Ok(None);}
    Ok(Some(Calibration{scale,offset,held_hull,pad,holdout,fit,uncertainty:displacement}))
}
fn position_registered(raw:&Value,model:&Calibration,canvas:Point,b:&mut Budget,c:&AtomicBool)->Result<Option<Value>>{
    let point=coordinate(raw)?;b.charge(32,c)?;
    for (&a,&z) in model.held_hull.iter().zip(model.held_hull.iter().cycle().skip(1)).take(model.held_hull.len()){
        if crate::native_geometry::orientation_2d([a,z,point],b,c)?==Ordering::Less{return Ok(None);}
    }
    let q:Point=std::array::from_fn(|k|point[k]*model.scale+model.offset[k]);
    let margin=model.pad as f64;
    if q.iter().enumerate().any(|(k,&value)|!value.is_finite()||value-margin<0.||value+margin>canvas[k]){
        return Ok(None);
    }
    Ok(Some(json!(q)))
}
fn registered_path(path:&Value,model:&Calibration,canvas:Point,b:&mut Budget,c:&AtomicBool)->Result<Option<Value>>{
    let bytes=crate::native_program::value_bytes(path,b.max_bytes.saturating_sub(b.live_bytes),0)?;
    b.reserve(bytes.checked_mul(2).ok_or("E_LIMIT: calibrated native path conversion")?)?;
    let mut converted=path.clone();
    if let Some(commands)=converted.get_mut("commands"){
        if converted_path_points_also_supplied(path){return Err("E_SCOPE: competing prototype geometry path coordinates".into());}
        let commands=commands.as_array_mut().ok_or("E_TYPE: actual native line/curve command path")?;
        for command in commands{
            let keys:&[&str]=match command["op"].as_str(){
                Some("move"|"M"|"line"|"L")=>&["point"],Some("quadratic"|"Q")=>&["control","point"],
                Some("cubic"|"C")=>&["control1","control2","point"],Some("close"|"Z")=>&[],
                _=>return Err("E_CAPABILITY: this calibration only transports native path coordinates".into()),
            };
            for &key in keys{
                let Some(value)=position_registered(&command[key],model,canvas,b,c)?else{return Ok(None);};
                command[key]=value;
            }
        }
    }else{
        let field=if converted.get("points").is_some(){"points"}else{"polygon"};
        let coordinates=converted[field].as_array_mut().ok_or("E_TYPE: exact native path registration coordinates")?;
        for raw in coordinates{
            let Some(point)=position_registered(raw,model,canvas,b,c)?else{return Ok(None);};
            *raw=point;
        }
    }
    Ok(Some(converted))
}
fn converted_path_points_also_supplied(path:&Value)->bool{path.get("points").is_some()||path.get("polygon").is_some()}
fn raster(template:&Value,width:u32,height:u32,b:&mut Budget,c:&AtomicBool)->Result<(image::RgbaImage,u64)>{
    let size=crate::native_program::value_bytes(template,b.max_bytes.saturating_sub(b.live_bytes),0)?;
    let memory=size.checked_mul(2).and_then(|v|v.checked_add(2048)).ok_or("E_LIMIT: actual enrolled native plate path copy")?;
    b.reserve(memory)?;b.charge(size,c)?;
    let result=(||->Result<_>{
        let mut path=template.as_object().filter(|v|v.get("closed")==Some(&Value::Bool(true)))
            .ok_or("E_SCOPE: independently authored closed native feature outline")?.clone();
        for key in ["stroke","strokeWidth","widths","opacity","fill","paintResource"]{path.remove(key);}
        path.insert("fill".into(),json!("#ffffffff"));
        let scene=json!({"width":width,"height":height,"paths":[path]});
        let no_assets=|_:&str,_:usize,_:&AtomicBool|->Result<Vec<u8>>{Err("E_PERMISSION: isolated exact enrolled path cannot resolve ambient raster resources".into())};
        let mut work=0;
        let result=crate::neutral_view::rasterize_illustration_observed(&scene,Some([width,height]),&no_assets,c,
            b.max_bytes.saturating_sub(b.live_bytes),b.max_work.saturating_sub(b.work),&mut work);
        b.charge(work,c)?;
        let (image,peak)=result?;
        let image_bytes=u64::try_from(image.as_raw().capacity())?;
        if image.dimensions()!=(width,height)||image_bytes>peak{return Err("E_INTEGRITY: isolated feature path retained the wrong canvas".into());}
        b.reserve(peak)?;b.release(peak-image_bytes);
        Ok((image,image_bytes))
    })();
    b.release(memory);result
}

// Each integral cell stores definite opaque support and possible nonzero
// support. Under the admitted global coordinate envelope erode the former
// and dilate the latter; partially covered pixels never force an identity.
struct AlphaSupport{counts:Vec<[u32;2]>,width:usize,height:usize,pitch:usize,pad:usize,bytes:u64}
impl AlphaSupport{
    fn new(image:&image::RgbaImage,pad:usize,b:&mut Budget,c:&AtomicBool)->Result<Self>{
        let width=usize::try_from(image.width())?;let height=usize::try_from(image.height())?;
        let pitch=width.checked_add(1).ok_or("E_LIMIT: calibrated raster integral width")?;
        let size=pitch.checked_mul(height.checked_add(1).ok_or("E_LIMIT: calibrated raster integral height")?).ok_or("E_LIMIT: calibrated raster integral extent")?;
        let bytes=u64::try_from(size)?.checked_mul(8).ok_or("E_LIMIT: simultaneous registered alpha envelopes")?;
        b.reserve(bytes)?;
        let mut counts=vec![[0u32;2];size];
        for y in 0..height{
            b.charge(u64::try_from(width)?.checked_mul(16).ok_or("E_LIMIT: registered mask integral work")?,c)?;
            let mut row=[0u32;2];
            for x in 0..width{
                let alpha=image.get_pixel(x as u32,y as u32).0[3];
                row[0]+=if alpha==255{1}else{0};row[1]+=if alpha>0{1}else{0};
                let top=counts[y*pitch+x+1];let at=(y+1)*pitch+x+1;
                counts[at]=[top[0]+row[0],top[1]+row[1]];
            }
        }
        Ok(Self{counts,width,height,pitch,pad,bytes})
    }
    fn at(&self,x:usize,y:usize)->(bool,bool){
        let x0=x.saturating_sub(self.pad);let y0=y.saturating_sub(self.pad);
        let x1=(x+self.pad+1).min(self.width);let y1=(y+self.pad+1).min(self.height);
        let corner=|x:usize,y:usize|self.counts[y*self.pitch+x];
        let a=corner(x0,y0);let z=corner(x1,y1);let u=corner(x1,y0);let v=corner(x0,y1);
        let sums:[i64;2]=std::array::from_fn(|k|i64::from(a[k])+i64::from(z[k])-i64::from(u[k])-i64::from(v[k]));
        let span=self.pad*2+1;
        (x1-x0==span&&y1-y0==span&&sums[0]==(span*span)as i64,sums[1]>0)
    }
}

pub(super) fn observe(observation:&Value,catalog:&Value,canvas:(u32,u32),b:&mut Budget,c:&AtomicBool)->Result<Value>{
    b.charge(0,c)?;
    if catalog["schema"]!="asterion.character-plate-feature-correspondence/1"||catalog["source"]!=observation["source"]||
        catalog["source"]==catalog["prototypeEvidence"]||catalog["extent"]!=json!([canvas.0,canvas.1]){
        return Err("E_BINDING: exact independent Character feature registration".into());
    }
    let minimum=count(&catalog["minimumOverlapPpm"])? as u128;
    let margin=count(&catalog["minimumSeparationPpm"])? as u128;
    if minimum==0||minimum>PPM||margin==0||margin>PPM{return Err("E_TYPE: owned feature overlap and distinction bounds".into());}
    let actual=rows(&observation["regions"])?;
    if actual.is_empty(){
        b.reserve(1024)?;
        return Ok(json!({"state":"unresolved-no-observed-components","assignments":[],"canonicalMutation":false}));
    }
    let prototypes=rows(&catalog["features"])?;
    if prototypes.is_empty(){return Err("E_TYPE: exact registered native feature catalog".into());}
    let (width,height)=(usize::try_from(canvas.0)?,usize::try_from(canvas.1)?);
    let extent=width.checked_mul(height).filter(|v|*v<=u32::MAX as usize).ok_or("E_LIMIT: actual registered feature raster")?;
    let pairs=actual.len().checked_mul(prototypes.len()).ok_or("E_LIMIT: independent Character match cells")?;
    let workspace=u64::try_from(extent)?.checked_mul(8).and_then(|v|v.checked_add((pairs as u64).checked_mul(384)?))
        .and_then(|v|v.checked_add(u64::try_from(actual.len()).ok()?.checked_mul(512)?))
        .ok_or("E_LIMIT: complete Character candidate overlap workspace")?;
    let baseline=b.live_bytes;
    b.reserve(workspace)?;
    let result=(||->Result<Value>{
        let mut owners=vec![usize::MAX;extent];
        let mut sizes=Vec::new();sizes.try_reserve_exact(actual.len())?;
        for (index,row) in actual.iter().enumerate(){
            let mut size=0usize;
            for span in rows(&row["spans"])?{
                let [y,l,r]=rows(span)? else{return Err("E_TYPE: exact actual source region span".into());};
                let row=count(y)?;let l=count(l)?;let r=count(r)?;
                if row>=height||l>=r||r>width{return Err("E_SCOPE: actual source region span outside its canvas".into());}
                b.charge(u64::try_from(r-l)?.checked_mul(8).ok_or("E_LIMIT: actual region overlap work")?,c)?;
                for owner in &mut owners[row*width+l..row*width+r]{
                    if *owner!=usize::MAX{return Err("E_INTEGRITY: unseeded source region spans are not mutually disjoint".into());}
                    *owner=index;size+=1;
                }
            }
            if size==0||size!=count(&row["visiblePixels"])?{return Err("E_INTEGRITY: actual unseeded component area".into());}
            sizes.push(u64::try_from(size)?);
        }
        let unavailable=|state:&str|json!({"state":state,"assignments":actual.iter().map(|row|
            json!({"component":row["localCandidate"],"feature":null,"state":"unresolved","possibleMatches":[]})).collect::<Vec<_>>(),
            "canonicalMutation":false,"hiddenOrUnseenFeaturesAssigned":false});
        let calibration=if !catalog["geometricRegistration"].is_null(){
            b.reserve(u64::try_from(count(&catalog["geometricRegistration"]["maximumLandmarks"])?)?.checked_mul(1024)
                .ok_or("E_LIMIT: actual retained calibration point workspaces")?)?;
            let Some(calibration)=calibrate(catalog,b,c)?else{return Ok(unavailable("unresolved-independent-geometric-registration"));};
            Some(calibration)
        }else{None};
        let mut scores=Vec::<Vec<Bound>>::new();scores.try_reserve_exact(prototypes.len())?;
        let mut identities=std::collections::BTreeSet::new();
        for feature in prototypes{
            let id=feature["feature"].as_str().filter(|v|!v.is_empty()).ok_or("E_TYPE: actual enrolled feature")?;
            if !identities.insert(id){return Err("E_SCOPE: nonunique enrolled Character feature paths".into());}
            let baseline=b.live_bytes;
            let source=if let Some(model)=&calibration{
                let Some(path)=registered_path(&feature["path"],model,[f64::from(canvas.0),f64::from(canvas.1)],b,c)?else{
                    // An unbounded competing feature cannot be ruled out by
                    // projecting its unsupported nominal location.
                    return Ok(unavailable("unresolved-feature-outside-heldout-registration-domain"));
                };
                Some(path)
            }else{None};
            let path_bytes=b.live_bytes.checked_sub(baseline).ok_or("E_LIMIT: native registered path accounting")?;
            let (mask,image_bytes)=raster(source.as_ref().unwrap_or(&feature["path"]),canvas.0,canvas.1,b,c)?;
            drop(source);b.release(path_bytes);
            let support=if let Some(model)=&calibration{Some(AlphaSupport::new(&mask,model.pad,b,c)?)}else{None};
            let mut inside=0u64;let mut possible=0u64;
            let mut overlap=vec![[0u64;2];actual.len()];
            for y in 0..height{
                b.charge(u64::try_from(width)?.checked_mul(8).ok_or("E_LIMIT: actual independent raster mask comparison")?,c)?;
                for x in 0..width{
                    let (certain,may)=if let Some(coverage)=&support{coverage.at(x,y)}else{
                        let alpha=mask.get_pixel(x as u32,y as u32).0[3];(alpha==255,alpha>0)
                    };
                    if !may{continue;}
                    possible+=1;
                    if certain{inside+=1;}
                    let owner=owners[y*width+x];
                    if owner!=usize::MAX{
                        overlap[owner][1]+=1;
                        if certain{overlap[owner][0]+=1;}
                    }
                }
            }
            if let Some(support)=support{let bytes=support.bytes;drop(support);b.release(bytes);}
            drop(mask);b.release(image_bytes);
            let ranges=overlap.into_iter().zip(&sizes).map(|([lo,hi],actual)|Bound{
                lower:[lo,*actual+possible-lo],
                upper:[hi,*actual+inside-lo],
            }).collect::<Vec<_>>();
            scores.push(ranges);
        }
        let mut assignments=Vec::new();assignments.try_reserve_exact(actual.len())?;
        for(i,row)in actual.iter().enumerate(){
            let mut unique=None;let mut count=0usize;let mut alternatives=Vec::new();
            for(j,column)in scores.iter().enumerate(){
                let own=column[i];
                let scan=actual.len().checked_add(prototypes.len()).ok_or("E_LIMIT: actual Character ambiguity comparison")?;
                b.charge(u64::try_from(scan)?.checked_mul(16).ok_or("E_LIMIT: actual Character ambiguity work")?,c)?;
                let across_features=scores.iter().enumerate().all(|(other,score)|other==j||clears_rival(own.lower,score[i].upper,margin));
                let across_components=column.iter().enumerate().all(|(other,score)|other==i||clears_rival(own.lower,score.upper,margin));
                if clears_minimum(own.lower,minimum)&&across_features&&across_components{count+=1;unique=Some(j);}
                if own.upper[0]>0{
                    alternatives.push(json!({"feature":prototypes[j]["feature"],"overlapLower":own.lower,"overlapUpper":own.upper}));
                }
            }
            let selected=unique.filter(|_|count==1);
            assignments.push(json!({"component":row["localCandidate"],"feature":selected.map(|j|prototypes[j]["feature"].clone()),
                "state":if selected.is_some(){"candidate-registered-visible-feature"}else{"unresolved"},
                "possibleMatches":alternatives}));
        }
        Ok(json!({"state":"independent-visible-candidates","source":catalog["source"],"prototypeEvidence":catalog["prototypeEvidence"],
            "registration":catalog["registration"],"form":catalog["form"],"representation":catalog["representation"],"prototypeDigest":catalog["prototypeDigest"],
            "scope":if calibration.is_some(){"unique conservative overlap after independently checked bounded out-of-sample same-form landmark registration"}
                else{"unique conservative raster overlap in independently enrolled same-form same-pixel frame"},
            "geometricRegistration":calibration.as_ref().map(|model|model.payload(catalog)),"assignments":assignments,"canonicalMutation":false,"hiddenOrUnseenFeaturesAssigned":false}))
    })();
    b.live_bytes=baseline;
    let value=result?;
    let bytes=crate::native_program::value_bytes(&value,b.max_bytes.saturating_sub(b.live_bytes),0)?;
    b.charge(bytes.div_ceil(16)+1,c)?;b.reserve(bytes)?;Ok(value)
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn actual_unseeded_components_need_mutual_unique_observed_feature_overlap(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<23);
        let observation=json!({"source":"actual-observation","regions":[
            {"localCandidate":"one","visiblePixels":4,"spans":[[1,1,3],[2,1,3]]},
            {"localCandidate":"two","visiblePixels":4,"spans":[[1,5,7],[2,5,7]]}]});
        let path=|x:usize|json!({"id":format!("feature-{x}"),"closed":true,"points":[[x,1],[x+2,1],[x+2,3],[x,3]]});
        let mut catalog=json!({"schema":"asterion.character-plate-feature-correspondence/1","source":"actual-observation",
            "prototypeEvidence":"original-independent","extent":[8,4],"minimumOverlapPpm":500000,"minimumSeparationPpm":100000,
            "features":[{"feature":"known-left","path":path(1)},{"feature":"known-right","path":path(5)}]});
        let good=observe(&observation,&catalog,(8,4),&mut b,&c).unwrap();
        assert_eq!(good["assignments"][0]["feature"],"known-left");
        assert_eq!(good["assignments"][1]["feature"],"known-right");
        catalog["features"][1]["path"]=path(1);
        let ambiguous=observe(&observation,&catalog,(8,4),&mut b,&c).unwrap();
        assert_eq!(ambiguous["assignments"][0]["state"],"unresolved");
        assert_eq!(ambiguous["assignments"][1]["state"],"unresolved");
        assert_eq!(ambiguous["canonicalMutation"],false);
    }
    #[test]
    fn exact_independent_registration_binds_offset_scaled_real_paths_and_abstains_outside_support(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<28,1<<29);
        let source="actual-observation-pixel-source";
        let span_rows=|x:usize,y:usize|(y..y+20).map(|p|json!([p,x,x+20])).collect::<Vec<_>>();
        let observation=json!({"source":source,"regions":[
            {"localCandidate":"first","visiblePixels":400,"spans":span_rows(20,22)},
            {"localCandidate":"second","visiblePixels":400,"spans":span_rows(56,56)}]});
        let path=|x:usize,y:usize|json!({"id":format!("feature-{x}-{y}"),"closed":true,"points":[[x,y],[x+10,y],[x+10,y+10],[x,y+10]]});
        let landmarks=|group:&str,coordinates:[[usize;2];4]|coordinates.into_iter().enumerate().map(|(i,[x,y])|json!({
            "landmark":format!("{group}-{i}"),"prototypePoint":[x,y],"observedPoint":[2*x+4,2*y+6],
            "state":"measured-visible","uncertaintyPixels":0.02,"sourceWork":group,"evidenceRoot":format!("evidence-{group}"),
            "captureLineage":[format!("capture-{group}")] })).collect::<Vec<_>>();
        let mut catalog=json!({"schema":"asterion.character-plate-feature-correspondence/1","source":source,
            "prototypeEvidence":"signed-other-prototype","prototypeDigest":"exact-enrolled-prototype","form":"signed-form","registration":"real-registration",
            "frame":"observed-pixels","extent":[96,96],"minimumOverlapPpm":350000,"minimumSeparationPpm":20000,
            "calibrationHandle":{"namespace":"registered-namespace","revision":"exact-reg-revision","object":"registered-namespace:calibration"},
            "geometricRegistration":{"mode":"bounded-positive-scale-plus-translation","targetFrame":"observed-pixels","targetExtent":[96,96],
                "prototypeFrame":"native-pixels","prototypeExtent":[48,48],"prototypeDigest":"exact-enrolled-prototype","form":"signed-form",
                "calibrationEvidence":"enrolled-separate-registration","fitEvidence":["evidence-fit"],"heldoutEvidence":["evidence-heldout"],
                "maximumLandmarks":12,"minimumScale":1.8,"maximumScale":2.2,"maximumFitErrorPixels":0.1,"maximumHeldoutErrorPixels":0.1,
                "minimumNormalizedLandmarkSpread":0.05,"maximumRasterPaddingPixels":4},
            "verifiedCalibration":{"schema":"asterion.character-controlled-plate-landmarks/1","registration":"real-registration",
                "measurementBasis":"independently-reviewed-visible-landmark-locations","sampleConvention":"top-left-pixel-centres",
                "observationSourceSha256":source,"prototypeEvidence":"signed-other-prototype","evidenceRoot":"enrolled-separate-registration",
                "targetFrame":"observed-pixels","targetExtent":[96,96],"prototypeFrame":"native-pixels","prototypeExtent":[48,48],
                "prototypeDigest":"exact-enrolled-prototype","form":"signed-form",
                "fit":landmarks("fit",[[2,2],[44,2],[44,44],[2,44]]),"heldout":landmarks("heldout",[[4,4],[42,4],[42,42],[4,42]])},
            "features":[{"feature":"known-first","path":path(8,8)},{"feature":"known-second","path":path(26,25)}]});
        let good=observe(&observation,&catalog,(96,96),&mut b,&c).unwrap();
        assert_eq!(good["assignments"][0]["feature"],"known-first");
        assert_eq!(good["assignments"][1]["feature"],"known-second");
        let received=&good["geometricRegistration"];
        assert!((received["offsetPixels"][0].as_f64().unwrap()-4.).abs()<1e-10);
        assert!((received["offsetPixels"][1].as_f64().unwrap()-6.).abs()<1e-10);
        assert!((received["scale"].as_f64().unwrap()-2.).abs()<1e-10);
        assert_eq!(good["geometricRegistration"]["rasterUncertaintyPaddingPixels"],2);

        let mut rejected=catalog.clone();
        rejected["verifiedCalibration"]["heldout"][0]["observedPoint"]=json!([15,20]);
        let weak=observe(&observation,&rejected,(96,96),&mut b,&c).unwrap();
        assert_eq!(weak["state"],"unresolved-independent-geometric-registration");
        assert!(weak["assignments"][0]["feature"].is_null());
        rejected["verifiedCalibration"]["heldout"][0]["sourceWork"]=json!("fit");
        assert!(observe(&observation,&rejected,(96,96),&mut b,&c).is_err());
        catalog["features"][0]["path"]=path(1,1);
        let extrapolated=observe(&observation,&catalog,(96,96),&mut b,&c).unwrap();
        assert_eq!(extrapolated["state"],"unresolved-feature-outside-heldout-registration-domain");
        assert!(extrapolated["assignments"].as_array().unwrap().iter().all(|v|v["feature"].is_null()));
    }

}
