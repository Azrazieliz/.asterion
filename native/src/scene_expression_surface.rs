//! Bind a renderer override to the exact original collision expressions
//! and retained path certified by the independent mechanics observer.
use super::{Asset,Result,Value};
use crate::owned_inference::Budget;
use std::{collections::{BTreeMap,BTreeSet},sync::atomic::AtomicBool};

pub(super) struct Bound<'a>{
    pub policy:&'a Value,
    by_mesh:BTreeMap<usize,&'a [Value]>,
}
impl<'a> Bound<'a>{
    pub fn rows(&self,mesh:usize)->Option<&'a [Value]>{self.by_mesh.get(&mesh).copied()}
    pub fn read(native:&Value,geometry:&'a Value,policy:&'a Value,asset:&Asset,b:&mut Budget,c:&AtomicBool)->Result<Option<Self>>{
        let Some(request)=geometry.get("expressionPoseComponents").filter(|v|!v.is_null())else{return Ok(None);};
        let roster=request.as_array().filter(|v|!v.is_empty()).ok_or("E_BINDING: nonempty original expression-rendered component roster")?;
        let proof=&native["timeline"]["coordinateProofBinding"];
        if proof["complete"]!=true||proof["coversWholeTrajectory"]!=true||proof["expressionPoseComponents"]!=*request||asset.rig.is_none(){
            return Err("E_BINDING: original expression pose needs the same complete independently verified geometry and clock".into());
        }
        let pins=crate::owned_mechanics::pose_binding::expression_pose_pins(&native["timeline"]["coordinatePath"],geometry,b,c)?;
        let expected=proof["expressionPosePins"].as_array().filter(|v|v.len()==2).ok_or("E_BINDING: original renderer pose pins")?;
        if expected.iter().zip(pins).any(|(v,pin)|v.as_str()!=Some(pin.as_str())){
            return Err("E_BINDING: renderer expression or actual solved clock was replaced".into());
        }
        let parts=native["parts"].as_array().or_else(||native["components"].as_array()).ok_or("E_BINDING: actual native component roster")?;
        let vertices=geometry["vertices"].as_array().ok_or("E_BINDING: original collision vertices")?;
        b.reserve(u64::try_from(roster.len())?.checked_mul(256).ok_or("E_LIMIT: original expression component roster")?)?;
        let mut ids=BTreeSet::new();
        for row in roster{
            b.charge(32,c)?;
            let id=row.as_str().filter(|s|!s.is_empty()).ok_or("E_BINDING: original expression component identity")?;
            if !ids.insert(id){return Err("E_BINDING: duplicate expression component identity".into());}
        }
        let mut by_mesh=BTreeMap::new();let mut at=0usize;
        for instance in &asset.instances{
            b.charge(64,c)?;
            let id=parts.get(instance.mesh).and_then(|v|v["id"].as_str()).ok_or("E_BINDING: original expression surface mesh identity")?;
            let z=at.checked_add(instance.geometry.positions.len()).ok_or("E_LIMIT: original finite expression pose span")?;
            let rows=vertices.get(at..z).ok_or("E_BINDING: original expression surface vertices absent")?;
            if ids.remove(id)&&by_mesh.insert(instance.mesh,rows).is_some(){
                return Err("E_BINDING: expression pose component is not uniquely owned".into());
            }
            at=z;
        }
        if !ids.is_empty()||at!=vertices.len(){return Err("E_BINDING: exact original expression component universe".into());}
        Ok(Some(Self{policy,by_mesh}))
    }
}
