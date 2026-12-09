//! Observable conventional playback evidence for two calibrated phases of
//! an original artwork texel. Inputs contain raw held-out measurements and
//! the accepted native output, never pixels used to condition the renderer.
use super::{count,Budget,Result,Value};
use serde_json::json;

struct Probe<'a>{
    id:&'a str, frame:usize, pixel:usize, original:[u8;4], native:[u8;4], limit:u8,
    readback:Option<[u8;4]>,
}
pub(super) struct PlaybackPaint<'a>{
    source:&'a str, witness:&'a str, region:&'a str, rest:[usize;2],
    canvas:(u32,u32), probes:[Probe<'a>;2], difference:u8,
}

fn label(value:&Value)->Result<&str>{
    Ok(value.as_str().filter(|s|!s.is_empty()&&s.len()<=512)
        .ok_or("E_BINDING: exact scoped playback paint identity")?)
}
fn byte(value:&Value)->Result<u8>{Ok(u8::try_from(count(value)?)?)}
fn rgba(value:&Value)->Result<[u8;4]>{
    let p=value.as_array().filter(|v|v.len()==4).ok_or("E_EVIDENCE: exact opaque conventional artwork probe RGBA")?;
    Ok([byte(&p[0])?,byte(&p[1])?,byte(&p[2])?,byte(&p[3])?])
}
fn delta(a:[u8;4],b:[u8;4])->u8{
    a.into_iter().zip(b).map(|(a,b)|a.abs_diff(b)).max().unwrap_or(0)
}

impl<'a> PlaybackPaint<'a>{
    pub(super) fn read(value:&'a Value,canvas:(u32,u32),frames:usize,b:&mut Budget<'_>)->Result<Option<Self>>{
        if value.is_null(){return Ok(None);}
        b.charge(512,0)?;
        if value["schema"]!="asterion.native-playback-temporal-paint/1"{
            return Err("E_BINDING: explicit native-to-conventional paint observation".into());
        }
        let source=label(&value["independentSourceSha256"])?;
        if source.len()!=64||!source.bytes().all(|v|v.is_ascii_digit()||matches!(v,b'a'..=b'f')){
            return Err("E_BINDING: exact held-out original paint source".into());
        }
        let region=label(&value["materialRegion"])?;
        let witness=label(&value["witnessId"])?;
        let xy=value["restPixel"].as_array().filter(|v|v.len()==2).ok_or("E_EVIDENCE: exact material point")?;
        let rest=[count(&xy[0])?,count(&xy[1])?];
        if rest[0]>=canvas.0 as usize||rest[1]>=canvas.1 as usize{
            return Err("E_BINDING: observed material point is outside the original chart".into());
        }
        let pixels=(canvas.0 as usize).checked_mul(canvas.1 as usize).ok_or("E_LIMIT: paint observation raster extent")?;
        let probe=|row:&'a Value|->Result<Probe<'a>>{
            let frame=count(&row["frame"])?;
            let pixel=count(&row["pixelIndex"])?;
            let limit=byte(&row["maximumAllowedRgbaError"])?;
            let original=rgba(&row["independentVisibleRgba"])?;
            let native=rgba(&row["actualRgba"])?;
            if frame>=frames||pixel>=pixels||limit>32||row["temporalRestMaterial"]!=true
                ||row["region"]!=region||row["actualRestPixel"]!=json!(rest)
                ||original[3]!=255||native[3]!=255||delta(original,native)>limit{
                return Err("E_EVIDENCE: actual independently observed opaque material must match the accepted native appearance".into());
            }
            Ok(Probe{id:label(&row["id"])?,frame,pixel,original,native,limit,readback:None})
        };
        let probes=[probe(&value["earlier"])?,probe(&value["later"])?];
        let difference=delta(probes[0].original,probes[1].original);
        let minimum=byte(&value["minimumOriginalColorChange"])?;
        if probes[0].id==probes[1].id||probes[0].frame>=probes[1].frame||difference<minimum
            ||u16::from(minimum)<=u16::from(probes[0].limit)+u16::from(probes[1].limit){
            return Err("E_EVIDENCE: conventional playback needs two distinct visible phases with independently distinguishable paint".into());
        }
        Ok(Some(Self{source,witness,region,rest,canvas,probes,difference}))
    }

    pub(super) fn wants(&self,index:usize)->bool{self.probes.iter().any(|p|p.frame==index)}

    pub(super) fn visit(&mut self,index:usize,raster:&image::RgbaImage,b:&mut Budget<'_>)->Result<()>{
        let Some(probe)=self.probes.iter_mut().find(|p|p.frame==index) else{return Ok(());};
        b.charge(80,0)?;
        if raster.dimensions()!=self.canvas||probe.readback.is_some(){
            return Err("E_EXPORT: exact nonrepeated conventional paint raster".into());
        }
        let width=self.canvas.0 as usize;
        let pixel=raster.get_pixel(u32::try_from(probe.pixel%width)?,u32::try_from(probe.pixel/width)?).0;
        if pixel!=probe.native||delta(pixel,probe.original)>probe.limit{
            return Err("E_UNACCEPTED: conventional playback changes independently observed artwork paint".into());
        }
        probe.readback=Some(pixel);
        Ok(())
    }

    pub(super) fn finish(&self,proof:&str,b:&mut Budget<'_>)->Result<Value>{
        b.charge(512,0)?;
        let first=self.probes[0].readback.ok_or("E_EXPORT: earlier observed pigment missing from conventional playback")?;
        let last=self.probes[1].readback.ok_or("E_EXPORT: later observed pigment missing from conventional playback")?;
        let measured=delta(first,last);
        if measured==0{return Err("E_UNACCEPTED: the two separately observed phases collapse into one playback pigment".into());}
        let rows=self.probes.iter().map(|p|json!({"id":p.id,"frame":p.frame,"pixelIndex":p.pixel,
            "reopenedRgba":p.readback,"maximumRgbaErrorObserved":p.readback.map(|v|delta(v,p.original))})).collect::<Vec<_>>();
        Ok(json!({"schema":"asterion.native-conventional-playback-paint-observation/1","witnessId":self.witness,
            "independentSourceSha256":self.source,"materialRegion":self.region,"restPixel":self.rest,
            "originalColorChange":self.difference,"reopenedColorChange":measured,"actualPaintProbes":rows,
            "proof":proof,"unseenMaterialRecovered":false,"canonicalAuthorityCreated":false}))
    }
}

#[cfg(test)]
mod future_playback_paint{
    use super::*;
    use std::sync::atomic::AtomicBool;

    #[test]
    fn observed_playback_requires_actual_changing_pixels_from_both_bound_rasters()->Result<()>{
        let cancel=AtomicBool::new(false);
        let mut b=Budget::new(crate::operative::Limits{work:1<<20,read_bytes:1<<20,output_bytes:1<<20,
            memory_bytes:16<<20,depth:32,branches:512},&cancel);
        let red=[255,0,0,255]; let green=[0,255,0,255];
        let row=|id,index,pixel,color|json!({"id":id,"frame":index,"pixelIndex":pixel,
            "independentVisibleRgba":color,"actualRgba":color,"temporalRestMaterial":true,
            "maximumAllowedRgbaError":1,"region":"foreground","actualRestPixel":[0,0]});
        let witness=json!({"schema":"asterion.native-playback-temporal-paint/1","independentSourceSha256":"a".repeat(64),
            "witnessId":"capture","materialRegion":"foreground","restPixel":[0,0],"minimumOriginalColorChange":64,
            "earlier":row("early",3,0,red),"later":row("late",7,1,green)});
        let mut verifier=PlaybackPaint::read(&witness,(2,1),10,&mut b)?.unwrap();
        let early=image::RgbaImage::from_pixel(2,1,image::Rgba(red));
        verifier.visit(3,&early,&mut b)?;
        assert!(verifier.finish("exact mock bytes", &mut b).is_err());
        assert!(verifier.visit(7,&early,&mut b).is_err());
        let mut late=early.clone();late.put_pixel(1,0,image::Rgba(green));
        verifier.visit(7,&late,&mut b)?;
        assert_eq!(verifier.finish("future bounded decoded rasters", &mut b)?["reopenedColorChange"],255);
        Ok(())
    }
}
