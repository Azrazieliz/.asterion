//! Geometric visibility over the actual retained spatial event path.
//! No sample is allowed to stand for continuous path coverage, and a
//! material can still make a geometrically visible point transparent.
use super::{bytes,clock_projection,evaluate,real,shape,size,Anchor,Budget,Path,Range,Result,State,Value,ZERO};
use crate::scene_asset::{event_perspective,EventPerspective};
use serde_json::json;
use std::{collections::BTreeSet,sync::atomic::AtomicBool};
type Point=[Range;3];
fn exact(p:[f64;3])->Point{p.map(Range::exact)}
fn sub(a:Point,z:Point)->Point{std::array::from_fn(|i|a[i].sub(z[i]))}
fn dot(a:Point,z:Point)->Range{a.into_iter().zip(z).fold(ZERO,|sum,(a,z)|sum.add(a.mul(z)))}
fn cross(a:Point,z:Point)->Point{std::array::from_fn(|i|a[(i+1)%3].mul(z[(i+2)%3]).sub(a[(i+2)%3].mul(z[(i+1)%3])))}

pub(super) struct Scope<'a>{camera:EventPerspective,subject:&'a Value,chosen:&'a Anchor<'a>,phases:BTreeSet<&'a str>,margin:f64,triangles:Vec<[usize;3]>,target:usize}
impl<'a> Scope<'a>{
    pub(super) fn read(scope:&'a Value,request:&'a Value,actor:&'a Anchor<'a>,target:&'a Anchor<'a>,recovery:&'a Anchor<'a>,geometry:&Value,
        view:&Value,extent:&Value,b:&mut Budget,c:&AtomicBool)->Result<Self>{
        if !shape(scope,&["schema","subject","phases","minimumScreenMarginPixels","maximumTriangles"])||
            scope["schema"]!="asterion.native-spatial-event-visibility/1"{
            return Err("E_TYPE: actual signed spatial event visibility scope".into());
        }
        let (subject,chosen)=match scope["subject"].as_str(){
            Some("actor")=>(&request["actor"],actor),Some("target")=>(&request["target"],target),Some("recoveryAnchor")=>(&request["recoveryAnchor"],recovery),
            _=>return Err("E_SCOPE: visibility must name an actual bound event material point".into()),
        };
        let mut phases=BTreeSet::new();
        for row in scope["phases"].as_array().filter(|v|!v.is_empty()&&v.len()<=5).ok_or("E_SCOPE: actual visibility event phases")?{
            b.charge(4,c)?;b.reserve(64)?;
            let phase=row.as_str().filter(|v|super::PHASES.contains(v)).ok_or("E_SCOPE: visibility phase is not an enrolled event phase")?;
            if !phases.insert(phase){return Err("E_SCOPE: repeated active visibility phase".into());}
        }
        Self::bind(scope,subject,chosen,phases,geometry,view,extent,b,c)
    }
    pub(super) fn read_action(scope:&Value,request:&'a Value,actor:&'a Anchor<'a>,target:&'a Anchor<'a>,geometry:&Value,
        view:&Value,extent:&Value,b:&mut Budget,c:&AtomicBool)->Result<Self>{
        if !shape(scope,&["schema","subject","minimumScreenMarginPixels","maximumTriangles"])||
            scope["schema"]!="asterion.native-spatial-action-visibility/1"{
            return Err("E_TYPE: actual signed variable spatial action visibility scope".into());
        }
        let (subject,chosen)=match scope["subject"].as_str(){
            Some("actor")=>(&request["actor"],actor),Some("target")=>(&request["target"],target),
            _=>return Err("E_SCOPE: action visibility must name its actual bound actor or target".into()),
        };
        Self::bind(scope,subject,chosen,BTreeSet::new(),geometry,view,extent,b,c)
    }
    fn bind(scope:&Value,subject:&'a Value,chosen:&'a Anchor<'a>,phases:BTreeSet<&'a str>,geometry:&Value,
        view:&Value,extent:&Value,b:&mut Budget,c:&AtomicBool)->Result<Self>{
        if chosen.weights.iter().any(|v|!v.defined||v.low<=0.){
            return Err("E_SCOPE: continuous visible anchor must lie strictly inside its actual oriented face".into());
        }
        let camera=event_perspective(view,extent)?;
        let margin=real(&scope["minimumScreenMarginPixels"])?;
        if margin<=0.||margin>=0.5*camera.width.min(camera.height){return Err("E_SCOPE: positive open viewport margin for continuous visibility".into());}
        let rows=geometry["triangles"].as_array().filter(|v|!v.is_empty()).ok_or("E_BINDING: actual visibility triangle universe")?;
        if rows.len()>size(&scope["maximumTriangles"])?{return Err("E_BUDGET: actual visibility occluder universe exceeds its signed grant".into());}
        let vertices=geometry["vertices"].as_array().ok_or("E_BINDING: actual visibility position universe")?.len();
        b.reserve(bytes(rows.len(),std::mem::size_of::<[usize;3]>())?)?;
        let mut triangles=Vec::new();triangles.try_reserve_exact(rows.len())?;
        let mut target=None;
        for (i,row) in rows.iter().enumerate(){
            b.charge(16,c)?;
            if row["source"]["component"]==subject["component"]&&row["source"]["triangle"]==subject["triangle"]&&target.replace(i).is_some(){
                return Err("E_BINDING: duplicate actual material visibility face".into());
            }
            let v=row["vertices"].as_array().filter(|v|v.len()==3).ok_or("E_BINDING: actual visibility triangle indices")?;
            let indices=[size(&v[0])?,size(&v[1])?,size(&v[2])?];
            if indices.iter().any(|i|*i>=vertices){return Err("E_BINDING: visibility surface escapes actual native vertex incidence".into());}
            triangles.push(indices);
        }
        Ok(Self{camera,subject,chosen,phases,margin,triangles,target:target.ok_or("E_BINDING: actual visibility target face disappeared")?})
    }
    pub(super) fn applies(&self,phase:&str)->bool{self.phases.contains(phase)}
    pub(super) fn identity(&self)->Value{json!({"subject":self.subject,"nativeViewBasisPinned":true,
        "projection":"perspective","minimumScreenMarginPixels":self.margin,"geometryOnly":true})}
}
#[derive(Clone,Copy,PartialEq,Eq)]
enum ResultCell{Clear,Unknown,Obstructed}
fn ray_against(eye:Point,p:Point,tri:[Point;3])->ResultCell{
    if eye.iter().chain(&p).chain(tri.iter().flatten()).any(|v|!v.defined){return ResultCell::Unknown;}
    for i in 0..3{
        let min=tri.iter().map(|v|v[i].low).fold(f64::INFINITY,f64::min);
        let max=tri.iter().map(|v|v[i].high).fold(f64::NEG_INFINITY,f64::max);
        if eye[i].low.min(p[i].low)>max||eye[i].high.max(p[i].high)<min{return ResultCell::Clear;}
    }
    let [a,z,q]=tri;
    let e1=sub(z,a);let e2=sub(q,a);
    let toward=sub(p,eye);let from=sub(eye,a);
    let normal=cross(e1,e2);
    let front=dot(normal,from);let back=dot(normal,sub(p,a));
    if front.defined&&back.defined&&(front.low>0.&&back.low>0.||front.high<0.&&back.high<0.){
        return ResultCell::Clear;
    }
    let axis=cross(toward,e2);let determinant=dot(e1,axis);
    if !determinant.defined||determinant.low<=0.&&determinant.high>=0.{return ResultCell::Unknown;}
    let v=cross(from,e1);
    let t=dot(e2,v).div(determinant);let u=dot(from,axis).div(determinant);let r=dot(toward,v).div(determinant);
    let w=Range::exact(1.).sub(u).sub(r);
    if [t,u,r,w].iter().any(|v|!v.defined){return ResultCell::Unknown;}
    if t.high<0.||t.low>1.||[u,r,w].iter().any(|v|v.high<0.){return ResultCell::Clear;}
    if t.low>0.&&t.high<1.&&[u,r,w].iter().all(|v|v.low>0.){return ResultCell::Obstructed;}
    ResultCell::Unknown
}
fn cell(scope:&Scope<'_>,vertices:&[Value],path:&Path<'_>,time:f64,u:Range,program:&Value,b:&mut Budget,c:&AtomicBool)->Result<ResultCell>{
    let live=b.live_bytes;
    let result=(||->Result<ResultCell>{
        let coordinates=|i|path.value(i,u,false);let velocity=|i|path.value(i,u,true);
        let state=State{coordinate:&coordinates,velocity:&velocity,time:Some(Range::exact(time).add(u.mul(Range::exact(path.dt))))};
        b.reserve(bytes(vertices.len(),std::mem::size_of::<Point>())?)?;
        let mut world=Vec::new();world.try_reserve_exact(vertices.len())?;
        for vertex in vertices{
            b.charge(6,c)?;
            let row=vertex["position"].as_array().filter(|v|v.len()==3).ok_or("E_BINDING: actual occluding position expression")?;
            world.push([evaluate(&row[0],&state,program,b,c)?,evaluate(&row[1],&state,program,b,c)?,evaluate(&row[2],&state,program,b,c)?]);
        }
        let [a,z,q]=scope.triangles[scope.target].map(|i|world[i]);
        let weights=scope.chosen.weights;
        let p=std::array::from_fn(|i|a[i].mul(weights[0]).add(z[i].mul(weights[1])).add(q[i].mul(weights[2])));
        let eye=exact(scope.camera.eye);
        let offset=sub(p,eye);
        let depth=dot(offset,exact(scope.camera.forward));
        let axis=dot(cross(sub(z,a),sub(q,a)),sub(eye,a));
        if !depth.defined||depth.low<=scope.camera.near||depth.high>=scope.camera.far||!axis.defined||axis.low<=0.{
            return Ok(ResultCell::Unknown);
        }
        let scale=Range::exact(scope.camera.scale);
        let x=Range::exact(scope.camera.width*0.5).add(scale.mul(dot(offset,exact(scope.camera.right))).div(depth));
        let y=Range::exact(scope.camera.height*0.5).sub(scale.mul(dot(offset,exact(scope.camera.up))).div(depth));
        if !x.defined||!y.defined||x.low<=scope.margin||x.high>=scope.camera.width-scope.margin
            ||y.low<=scope.margin||y.high>=scope.camera.height-scope.margin{return Ok(ResultCell::Unknown);}
        let mut complete=true;
        for (i,triangle) in scope.triangles.iter().enumerate(){
            if i==scope.target{continue;}
            b.charge(192,c)?;
            match ray_against(eye,p,triangle.map(|v|world[v])){
                ResultCell::Clear=>(),ResultCell::Unknown=>complete=false,ResultCell::Obstructed=>return Ok(ResultCell::Obstructed),
            }
        }
        Ok(if complete{ResultCell::Clear}else{ResultCell::Unknown})
    })();
    b.live_bytes=live;result
}
pub(super) fn observe(scope:&Scope<'_>,geometry:&Value,times:&[Value],states:&[Value],start:usize,end:usize,cubic:bool,program:&Value,
    depth:u32,min:f64,maximum:usize,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let baseline=b.live_bytes;
    let result=(||->Result<_>{
        let vertices=geometry["vertices"].as_array().ok_or("E_BINDING: complete raw visibility domain")?;
        b.reserve(bytes(end.saturating_sub(start),1024)?.checked_add(bytes(depth as usize+2,64)?).ok_or("E_LIMIT: actual visibility output history")?)?;
        let mut intervals=Vec::new();let mut complete=true;
        for step in start..end{
            let numeric=b.live_bytes;
            let load=|value:&Value,key:&str,b:&mut Budget|->Result<Vec<f64>>{
                let values=value[key].as_array().ok_or("E_BINDING: actual retained visibility coordinates")?;
                b.reserve(bytes(values.len(),8)?)?;
                let mut out=Vec::new();out.try_reserve_exact(values.len())?;
                for v in values{b.charge(4,c)?;out.push(real(v)?);}Ok(out)
            };
            let (time,dt)=clock_projection(&times[step],&times[step+1])?;
            let (a,z,av,zv)=(load(&states[step],"coordinates",b)?,load(&states[step+1],"coordinates",b)?,
                load(&states[step],"velocity",b)?,load(&states[step+1],"velocity",b)?);
            if a.len()!=z.len()||a.len()!=av.len()||a.len()!=zv.len(){return Err("E_BINDING: actual visibility phase space".into());}
            let path=Path{previous:&a,current:&z,previous_velocity:&av,current_velocity:&zv,dt,cubic};
            let mut work=Vec::new();work.try_reserve_exact(depth as usize+2)?;work.push((0.,1.,0u32));
            let (mut verified,mut obstruction,mut count,mut cursor)=(true,false,0usize,0.);
            while let Some((a,z,level))=work.pop(){
                b.charge(12,c)?;
                let proof=if count<maximum{count+=1;cell(scope,vertices,&path,time,Range::interval(a,z),program,b,c)?}
                    else{ResultCell::Unknown};
                if proof==ResultCell::Unknown&&count<maximum&&level<depth&&z-a>min{
                    let mid=a+(z-a)*0.5;
                    if mid>a&&mid<z{work.push((mid,z,level+1));work.push((a,mid,level+1));continue;}
                }
                if a!=cursor||z<=a{return Err("E_INVARIANT: incomplete spatial geometric-visibility interval coverage".into());}
                cursor=z;verified&=proof==ResultCell::Clear;obstruction|=proof==ResultCell::Obstructed;
            }
            if cursor!=1.{return Err("E_INVARIANT: geometric visibility did not cover an actual solver interval".into());}
            drop((a,z,av,zv,work));b.live_bytes=numeric;
            b.reserve(1024)?;complete&=verified;
            intervals.push(json!({"solverInterval":step,"complete":verified,"observedGeometricSegmentObstruction":obstruction,"visitedSubcells":count}));
        }
        Ok(json!({"complete":complete,"independentTriangleUniverse":scope.triangles.len(),"intervals":intervals,
            "signedViewScope":scope.identity(),"rasterPixelVisibilityProved":false}))
    })();
    b.live_bytes=baseline;
    if let Ok(value)=&result{let e=super::super::held(value,b,c)?;b.reserve(e)?;}
    result
}

#[cfg(test)]
mod tests{
    use super::*;
    use super::super::Axis;
    #[test]
    fn actual_event_visibility_covers_all_geometry_and_rejects_an_obstructing_face(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<25);
        let point=|position|json!({"position":position});
        let mut vertices=[
            point([-1.,-1.,0.]),point([1.,-1.,0.]),point([0.,1.,0.]),
            point([10.,-1.,1.]),point([12.,-1.,1.]),point([11.,1.,1.])];
        let geometry=|vertices:&[Value]|json!({"vertices":vertices,"triangles":[
            {"source":{"component":"subject","triangle":0},"vertices":[0,1,2]},
            {"source":{"component":"obstruction","triangle":0},"vertices":[3,4,5]}]});
        let a=Anchor{axes:[[Axis::Static(ZERO);3];3],weights:[Range::exact(1.).div(Range::exact(3.));3]};
        let request=json!({"actor":{"component":"subject","triangle":0}});
        let rule=json!({"schema":"asterion.native-spatial-event-visibility/1","subject":"actor","phases":["hold"],
            "minimumScreenMarginPixels":1.,"maximumTriangles":2});
        let view=json!({"camera":{"projection":"perspective","position":[0.,0.,2.],"target":[0.,0.,0.],
            "up":[0.,1.,0.],"verticalFovDegrees":60.,"near":0.1,"far":10.}});
        let extent=json!([128,128]);
        let path=Path{previous:&[0.],previous_velocity:&[0.],current:&[0.],current_velocity:&[0.],dt:1.,cubic:false};
        let program=json!({"maximumExpressionNodes":64,"maximumExpressionDepth":16});
        let first=geometry(&vertices);
        let scope=Scope::read(&rule,&request,&a,&a,&a,&first,&view,&extent,&mut b,&c).unwrap();
        assert!(scope.applies("hold")&&!scope.applies("rest"));
        assert!(cell(&scope,&vertices,&path,0.,Range::interval(0.,1.),&program,&mut b,&c).unwrap()==ResultCell::Clear);
        vertices[3]=point([-1.,-1.,1.]);vertices[4]=point([1.,-1.,1.]);vertices[5]=point([0.,1.,1.]);
        assert!(cell(&scope,&vertices,&path,0.,Range::interval(0.,1.),&program,&mut b,&c).unwrap()==ResultCell::Obstructed);
        let mut isolated=view;isolated["isolation"]=json!([0]);
        assert!(Scope::read(&rule,&request,&a,&a,&a,&first,&isolated,&extent,&mut b,&c).is_err());
    }
}
