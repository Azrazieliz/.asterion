//! Sample one optical trajectory for both E04 projection and E03 triangle
//! pages. World-space stage positions are not estimated from camera pixels.
use super::*;

#[derive(Clone,Copy)]
struct Key{frame:usize,pose:[f64;7]}
pub(super) struct Path{
    keys:Vec<Key>,ease:bool,pub(super) nearest:f64,focus:Option<staging::Movement>
}

pub(in super::super) fn reserve(q:&Value)->Result<u64>{
    let mut size=0usize;
    for list in [q.get("cameraKeys"),q.get("focus").and_then(|v|v.get("path"))].into_iter().flatten(){
        let count=list.as_array().ok_or("E_SHAPE: ordered camera path")?.len();
        size=size.checked_add(count).ok_or("E_LIMIT: E04 optical track")?;
    }
    if size==0{return Ok(0)}
    Ok(u64::try_from(product(&[size,4096])?)?)
}

// Weighted harmonic mean of secants. Zero derivative at a turn, endpoints
// and holds; no ringing through a subject or lens overshoot between keys.
fn velocity(left:Key,center:Key,right:Key,i:usize)->f64{
    let h=(center.frame-left.frame)as f64;
    let k=(right.frame-center.frame)as f64;
    let a=(center.pose[i]-left.pose[i])/h;
    let z=(right.pose[i]-center.pose[i])/k;
    if a==0.||z==0.||a.is_sign_negative()!=z.is_sign_negative(){return 0.}
    let w=2.*k+h;let v=k+2.*h;
    (w+v)/(w/a+v/z)
}

impl Path{
    pub(super) fn read(q:&Value,duration:usize,a:[f64;7],z:[f64;7],b:&mut Budget<'_>)->Result<Self>{
        let middle=match q.get("cameraKeys"){
            Some(v)=>v.as_array().filter(|v|!v.is_empty()).ok_or("E_SHAPE: interior camera keys")?.as_slice(),
            None=>&[],
        };
        if middle.len()>duration.saturating_sub(2){return Err("E_CLOCK: excess E04 camera keys".into())}
        let mut keys=Vec::new();
        keys.try_reserve_exact(middle.len()+2)?;
        keys.push(Key{frame:0,pose:a});
        let mut nearest=a[2].min(z[2]);
        for row in middle{
            b.check()?;b.charge(1024,0)?;
            let frame=positive(&row["frame"])?;
            if row.as_object().is_none_or(|v|v.len()!=2)||frame>=duration-1||
                keys.last().is_none_or(|before|frame<=before.frame){
                return Err("E_CLOCK: E04 camera keys must be ordered interior frames".into())
            }
            let values=pose(&row["pose"])?;
            nearest=nearest.min(values[2]);
            keys.push(Key{frame,pose:values});
        }
        keys.push(Key{frame:duration-1,pose:z});
        let ease=match q["interpolation"].as_str(){
            Some("linear")=>false,Some("ease")=>true,_=>return Err("E_TYPE: camera interpolation".into())
        };
        let focus=if let Some(row)=q.get("focus"){
            let id=operative::field(row,"id")?;
            if id.len()!=36||row.as_object().is_none_or(|v|v.len()!=3){return Err("E_TYPE: E04 tracking identifier".into())}
            let track=staging::Movement::read(row,duration,nearest,b)?;
            if q["mode"]=="project"{
                let layers=q["layers"].as_array().ok_or("E_IDENTITY: missing E04 tracking target")?;
                b.charge((layers.len()as u64).saturating_mul(128),0)?;
                let selected=layers.iter().find(|v|v["id"]==id).ok_or("E_IDENTITY: absent tracked plate")?;
                if selected["path"]!=row["path"]||selected["ease"]!=row["ease"]{
                    return Err("E_IDENTITY: the camera must follow the actual authored path".into())
                }
            }
            Some(track)
        }else{None};
        Ok(Self{keys,ease,nearest,focus})
    }
    pub(super) fn custom(&self)->bool{self.keys.len()>2||self.focus.is_some()}
    fn interpolate(&self,frame:usize)->[f64;7]{
        let next=self.keys.partition_point(|k|k.frame<=frame);
        if next==self.keys.len(){return self.keys[next-1].pose}
        let a=self.keys[next-1];let z=self.keys[next];
        if frame==a.frame{return a.pose}
        let span=(z.frame-a.frame)as f64;
        let t=(frame-a.frame)as f64/span;
        if !self.ease||self.keys.len()==2{
            let f=if self.ease{t*t*(3.-2.*t)}else{t};
            return std::array::from_fn(|i|a.pose[i]*(1.-f)+z.pose[i]*f);
        }
        std::array::from_fn(|i|{
            let start=if next>=2{velocity(self.keys[next-2],a,z,i)}else{0.};
            let stop=if next+1<self.keys.len(){velocity(a,z,self.keys[next+1],i)}else{0.};
            let smooth=t*t*(3.-2.*t);
            let value=(1.-smooth)*a.pose[i]+smooth*z.pose[i]+span*t*(1.-t)*((1.-t)*start-t*stop);
            value.clamp(a.pose[i].min(z.pose[i]),a.pose[i].max(z.pose[i]))
        })
    }
    pub(super) fn at(&self,frame:usize)->Result<[f64;7]>{
        let mut optical=self.interpolate(frame);
        if let Some(path)=&self.focus{
            let [x,y,z,_,_,_]=path.at(frame)?;
            // The stored aim is the intersection with the backdrop. Project
            // the moving 3D center through the eye, then add authored lead.
            let (ox,oy)=(optical[0],optical[1]);
            let factor=optical[2]/(optical[2]+z);
            optical[3]+=ox+factor*(x-ox);
            optical[4]+=oy+factor*(y-oy);
        }
        if optical.iter().any(|v|!v.is_finite())||optical[2]<=0.||optical[6]<=0.||optical[6]>=180.{
            return Err("E_GEOMETRY: non-finite E04 optical path".into())
        }
        Ok(optical)
    }
}
