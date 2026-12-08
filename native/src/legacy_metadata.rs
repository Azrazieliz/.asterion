//! Bounded compatibility metadata admission for the existing v1/v2 readers.
//! Canonical bytes are checked in place (no unbounded rebuilt JSON string).
use crate::{native_program,operative::{self,Budget,Limits},Result};
use serde_json::Value;
use std::sync::atomic::AtomicBool;

const COMPATIBILITY_MEMORY:u64=256<<20;
pub(crate) fn free_after(value:&Value)->Result<u64>{
    COMPATIBILITY_MEMORY.checked_sub(native_program::value_bytes(value,COMPATIBILITY_MEMORY,0)?)
        .ok_or_else(||"E_RESOURCE_EXHAUSTED: retained compatibility manifest".into())
}

struct Canonical<'a>{source:&'a [u8],cursor:usize}
impl Canonical<'_>{
    fn exact(&mut self,bytes:&[u8])->Result<()>{
        let end=self.cursor.checked_add(bytes.len()).ok_or("E_LIMIT: compatibility JSON cursor")?;
        if self.source.get(self.cursor..end)!=Some(bytes){return Err("E_ENCODING: noncanonical compatibility metadata".into());}
        self.cursor=end;Ok(())
    }
    fn text(&mut self,value:&str,b:&mut Budget<'_>)->Result<()>{
        b.charge((value.len()as u64).div_ceil(4)+1,0)?;
        self.exact(b"\"")?;
        for c in value.chars(){
            match c{
                '"' =>self.exact(b"\\\"")?, '\\'=>self.exact(b"\\\\")?,
                '\u{8}'=>self.exact(b"\\b")?, '\u{9}'=>self.exact(b"\\t")?,
                '\u{a}'=>self.exact(b"\\n")?, '\u{c}'=>self.exact(b"\\f")?,
                '\u{d}'=>self.exact(b"\\r")?,
                '\u{20}'..='\u{7e}'=>self.exact(&[c as u8])?,
                _=>{
                    const HEX:&[u8;16]=b"0123456789abcdef";
                    for unit in c.encode_utf16(&mut [0u16;2]){
                        let n=*unit as usize;
                        self.exact(&[b'\\',b'u',HEX[n>>12],HEX[(n>>8)&15],HEX[(n>>4)&15],HEX[n&15]])?;
                    }
                }
            }
        }
        self.exact(b"\"")
    }
    fn value(&mut self,value:&Value,b:&mut Budget<'_>,depth:u32,free:u64)->Result<()>{
        if depth>=b.limits.depth{return Err("E_RESOURCE_EXHAUSTED: compatibility metadata depth".into());}
        b.charge(1,0)?;
        match value{
            Value::Null=>self.exact(b"null"),
            Value::Bool(v)=>self.exact(if *v{b"true"}else{b"false"}),
            Value::Number(v)=>{
                let integer=v.as_i64().filter(|n|n.unsigned_abs()<=9_007_199_254_740_991).ok_or("E_TYPE: compatibility metadata integer")?;
                self.exact(integer.to_string().as_bytes())
            }
            Value::String(v)=>self.text(v,b),
            Value::Array(values)=>{
                self.exact(b"[")?;
                for (i,v) in values.iter().enumerate(){if i>0{self.exact(b",")?;}self.value(v,b,depth+1,free)?;}
                self.exact(b"]")
            }
            Value::Object(object)=>{
                self.exact(b"{")?;
                let count=object.len();
                let index=(count as u64).checked_mul(std::mem::size_of::<(&String,&Value)>()as u64)
                    .ok_or("E_LIMIT: compatibility canonical key index")?;
                let child=free.checked_sub(index).ok_or("E_RESOURCE_EXHAUSTED: live compatibility canonical key indexes")?;
                let key_size=object.keys().map(String::len).max().unwrap_or(0)as u64;
                let comparisons=(count as u64).checked_mul(u64::from(u64::BITS-(count as u64).leading_zeros())+1)
                    .and_then(|n|n.checked_mul(key_size.div_ceil(8)+1)).ok_or("E_LIMIT: compatibility key comparison work")?;
                b.charge(comparisons,0)?;
                let mut entries=Vec::new();entries.try_reserve_exact(count)?;
                if entries.capacity()>count{return Err("E_RESOURCE_EXHAUSTED: compatibility key index allocation".into());}
                entries.extend(object.iter());
                entries.sort_unstable_by(|(x,_),(y,_)|x.encode_utf16().cmp(y.encode_utf16()));
                for (i,(key,v)) in entries.into_iter().enumerate(){
                    if i>0{self.exact(b",")?;}self.text(key,b)?;self.exact(b":")?;self.value(v,b,depth+1,child)?;
                }
                self.exact(b"}")
            }
        }
    }
}

pub(crate) fn parse(raw:&[u8],digest:Option<&str>,maximum:u64)->Result<Value>{
    use sha2::{Digest,Sha256};
    let cancel=AtomicBool::new(false);
    let mut limits=Limits::default();limits.memory_bytes=limits.memory_bytes.min(maximum);
    // The compatibility profile has its own existing 32 MiB record bound;
    // allow its bounded validation and hashing, not a document-owned budget.
    limits.work=100_000_000;
    let (value,work)=crate::host::parse_json_metered(raw,limits.clone(),&cancel)?;
    let free=limits.memory_bytes.checked_sub(raw.len()as u64)
        .and_then(|n|n.checked_sub(native_program::value_bytes(&value,n,0).ok()?))
        .and_then(|n|n.checked_sub(4096)).ok_or("E_RESOURCE_EXHAUSTED: compatibility metadata and canonical scratch")?;
    let mut b=Budget::new(limits,&cancel);b.charge(work,0)?;
    if let Some(expected)=digest{
        b.charge((raw.len()as u64).div_ceil(16)+1,0)?;
        if format!("{:x}",Sha256::digest(raw))!=expected{return Err("E_INTEGRITY: compatibility metadata digest".into());}
    }
    let mut encoding=Canonical{source:raw,cursor:0};encoding.value(&value,&mut b,0,free)?;
    if encoding.cursor!=raw.len(){return Err("E_ENCODING: trailing compatibility metadata".into());}
    Ok(value)
}

#[cfg(test)]
mod future_compatibility_fixtures{
    use super::*;
    #[test]fn canonical_bytes_follow_legacy_utf16_order_and_reject_representational_aliases()->Result<()>{
        let value=serde_json::json!({"\u{ffff}":"\u{7f}","😀":"quote \" \u{0}\n/","alpha":[true,0,null]});
        let raw=crate::canonical(&value)?;
        assert_eq!(parse(raw.as_bytes(),None,1<<20)?,value);
        assert!(parse(br#"{ "a":1}"#,None,1<<20).is_err());
        assert!(parse(br#"{"a":1,"a":1}"#,None,1<<20).is_err());
        assert!(parse(raw.as_bytes(),None,128).is_err());
        assert!(parse(raw.as_bytes(),Some(&"0".repeat(64)),1<<20).is_err());
        Ok(())
    }
}
