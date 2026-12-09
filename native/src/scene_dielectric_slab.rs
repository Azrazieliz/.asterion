//! Effective parallel dielectric sheet: two incoherent optical interfaces
//! separated by a signed normal thickness. The outgoing background ray
//! keeps its line; this law solves forward radiance, not lateral refraction,
//! coherent films, or separate reflected images.
use super::{vector3,Result,V3,Value};

#[derive(Clone,Copy,Debug,PartialEq)]
pub(super) struct Law{relative_index:V3,absorption_inverse_metres:V3,normal_thickness_metres:f32}
impl Law{
    pub(super) fn read(v:&Value)->Result<Self>{
        if v["schema"]!="asterion.native-parallel-dielectric-slab-transmission/1"||
            v.as_object().is_none_or(|m|m.len()!=4){
            return Err("E_TYPE: exact native parallel dielectric slab port".into());
        }
        let relative_index=vector3(&v["relativeRefractiveIndexLinearRGB"])?;
        let absorption_inverse_metres=vector3(&v["inverseMetresLinearRGB"])?;
        let normal_thickness_metres=v["normalThicknessMetres"].as_f64().filter(|n|*n>0.&&*n<=f64::from(f32::MAX))
            .ok_or("E_RANGE: actual dielectric sheet normal thickness in metres")? as f32;
        // A surrounding medium identical on both sides is implicit. This
        // low-to-high interface is not treated as an arbitrary medium stack.
        if normal_thickness_metres<=0.||relative_index.iter().any(|n|*n<1.)||
            absorption_inverse_metres.iter().any(|n|*n<0.){
            return Err("E_RANGE: finite nonnegative Beer coefficient and slab index >= its exterior".into());
        }
        Ok(Self{relative_index,absorption_inverse_metres,normal_thickness_metres})
    }
    pub(super) fn transmission(self,cosine:f64)->V3{
        let cosine=cosine.abs().min(1.);
        std::array::from_fn(|k|{
            let index=f64::from(self.relative_index[k]);
            let depth=f64::from(self.absorption_inverse_metres[k])*f64::from(self.normal_thickness_metres);
            if index==1.{
                return if depth==0.{1.}else if cosine==0.{0.}else{libm::exp(-depth/cosine)as f32};
            }
            if cosine==0.{return 0.;}
            // Snell's law, with an explicit positive in-medium cosine.
            let internal=libm::sqrt(((index-1.)*(index+1.)+cosine*cosine)/(index*index));
            let one_way=libm::exp(-depth/internal);
            // Do not subtract an almost-unity reflectance at grazing
            // incidence. The transmission factor follows by summing the
            // incoherent geometric series of internal round trips per s/p.
            let channel=|a:f64,z:f64|{
                let cross=(4.*a*z/((a+z)*(a+z))).clamp(0.,1.);
                let lost=1.-cross;
                let one_minus_round_trip_amplitude=-libm::expm1(-depth/internal)+one_way*cross;
                if one_minus_round_trip_amplitude<=0.{return 0.;}
                one_way*cross*cross/(one_minus_round_trip_amplitude*(1.+one_way*lost))
            };
            (0.5*(channel(cosine,index*internal)+channel(index*cosine,internal))).clamp(0.,1.)as f32
        })
    }
}
