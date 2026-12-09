//! Metered connectivity of already independently observed source charts.
//! The root is a graph identity, not a vote or a replacement authority.
use crate::{owned_inference::Budget,Result};
use std::sync::atomic::AtomicBool;

pub(super) struct ChartLinks{
    parent:Vec<usize>,
    remaining:usize,
}
impl ChartLinks{
    pub(super) fn new(count:usize,b:&mut Budget,c:&AtomicBool)->Result<Self>{
        if count==0{return Err("E_BINDING: actual independent chart roster is empty".into());}
        b.reserve(u64::try_from(count)?.checked_mul(std::mem::size_of::<usize>()as u64).ok_or("E_LIMIT: retained original chart links")?)?;
        b.charge(u64::try_from(count)?,c)?;
        let mut parent=Vec::new();parent.try_reserve_exact(count)?;
        parent.extend(0..count);
        Ok(Self{parent,remaining:count})
    }
    fn root(&mut self,mut index:usize,b:&mut Budget,c:&AtomicBool)->Result<usize>{
        if index>=self.parent.len(){return Err("E_BINDING: chart link leaves actual original roster".into());}
        while self.parent[index]!=index{
            b.charge(8,c)?;
            self.parent[index]=self.parent[self.parent[index]];
            index=self.parent[index];
        }
        Ok(index)
    }
    pub(super) fn link(&mut self,first:usize,last:usize,b:&mut Budget,c:&AtomicBool)->Result<()> {
        b.charge(16,c)?;
        let a=self.root(first,b,c)?;let z=self.root(last,b,c)?;
        if a!=z{self.parent[a.max(z)]=a.min(z);self.remaining-=1;}
        Ok(())
    }
    pub(super) fn connected(&self)->bool{self.remaining==1}
}
