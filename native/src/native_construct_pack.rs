//! Compact, exact host staging transport. Only the authenticated host
//! supplies this file. The signed plan still determines every typed chunk,
//! raw hash, position and extent; there are no per-chunk source paths.
use super::*;

pub(super) struct Pack {
    input: std::fs::File,
    offset: u64,
    extent: u64,
}

impl Pack {
    pub(super) fn open(
        value: Option<&Value>,
        budget: &mut operative::Budget<'_>,
    ) -> Result<Option<Self>> {
        let Some(value) = value else {
            return Ok(None);
        };
        if value.as_object().is_none_or(|row| {
            row.len() != 2 || !row.contains_key("path") || !row.contains_key("bytes")
        }) {
            return Err("E_TYPE: exact private source pack locator".into());
        }
        let path = Path::new(operative::field(value, "path")?);
        let extent = value["bytes"]
            .as_u64()
            .filter(|n| (1..=9_007_199_254_740_991u64).contains(n))
            .ok_or("E_LIMIT: bounded private source pack extent")?;
        if extent >= budget.limits.read_bytes.saturating_sub(budget.read_bytes) {
            return Err("E_RESOURCE_EXHAUSTED: private pack read budget".into());
        }
        budget.branch()?;
        if !std::fs::symlink_metadata(path)?.file_type().is_file() {
            return Err("E_PERMISSION: private source pack must be an ordinary file".into());
        }
        let input = std::fs::File::open(path)?;
        let observed = input.metadata()?;
        if !observed.is_file() || observed.len() != extent {
            return Err("E_INTEGRITY: selected private pack extent differs".into());
        }
        Ok(Some(Self {
            input,
            offset: 0,
            extent,
        }))
    }

    pub(super) fn read(
        &mut self,
        descriptor: &Value,
        limits: ReadLimits,
        budget: &mut operative::Budget<'_>,
    ) -> Result<Vec<u8>> {
        if descriptor.as_object().is_none_or(|row| {
            row.len() != 5
                || [
                    "kind",
                    "offset",
                    "length",
                    "expectedDigest",
                    "expectedSha256",
                ]
                .iter()
                .any(|k| !row.contains_key(*k))
        }) {
            return Err("E_PERMISSION: packed native chunks require exact typed extents and digests, not individual sources".into());
        }
        let length = descriptor["length"]
            .as_u64()
            .filter(|n| *n > 0 && *n <= limits.raw_record_bytes)
            .ok_or("E_LIMIT: packed native chunk extent")?;
        let end = self
            .offset
            .checked_add(length)
            .filter(|n| *n <= self.extent)
            .ok_or("E_INTEGRITY: packed chunk exceeds retained source")?;
        if descriptor["offset"].as_u64() != Some(self.offset) {
            return Err(
                "E_INTEGRITY: packed chunk does not occupy its exact contiguous source range"
                    .into(),
            );
        }
        budget.charge(
            length
                .checked_mul(2)
                .and_then(|n| n.checked_add(1))
                .ok_or("E_LIMIT: packed source chunk work")?,
            length,
        )?;
        let n = usize::try_from(length)?;
        let mut data = Vec::new();
        data.try_reserve_exact(n)?;
        (&mut self.input).take(length).read_to_end(&mut data)?;
        if data.len() != n
            || format!("{:x}", Sha256::digest(&data))
                != operative::field(descriptor, "expectedSha256")?
        {
            return Err("E_INTEGRITY: acquired packed chunk changed".into());
        }
        self.offset = end;
        Ok(data)
    }

    pub(super) fn finish(mut self, budget: &mut operative::Budget<'_>) -> Result<()> {
        budget.charge(1, 1)?;
        if self.offset != self.extent
            || self.input.metadata()?.len() != self.extent
            || self.input.read(&mut [0u8; 1])? != 0
        {
            return Err(
                "E_INTEGRITY: private source pack was only partly consumed or its extent changed"
                    .into(),
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(offset: u64, raw: &[u8]) -> Value {
        json!({"kind":6,"offset":offset,"length":raw.len(),"expectedDigest":Digest::chunk(ChunkKind::NATIVE,raw).to_string(),
               "expectedSha256":format!("{:x}",Sha256::digest(raw))})
    }

    #[test]
    fn one_pinned_pack_only_accepts_complete_exact_ranges() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("pack");
        std::fs::write(&path, b"abcdef")?;
        let control = json!({"path":path,"bytes":6});
        let cancel = AtomicBool::new(false);
        let mut b = operative::Budget::new(operative::Limits::default(), &cancel);
        let mut pack = Pack::open(Some(&control), &mut b)?.unwrap();
        assert!(pack
            .read(&row(1, b"abc"), ReadLimits::default(), &mut b)
            .is_err());
        let mut individual = row(0, b"abc");
        individual["path"] = json!(path);
        assert!(pack
            .read(&individual, ReadLimits::default(), &mut b)
            .is_err());
        assert_eq!(
            pack.read(&row(0, b"abc"), ReadLimits::default(), &mut b)?,
            b"abc"
        );
        assert!(pack.finish(&mut b).is_err());
        let mut pack = Pack::open(Some(&control), &mut b)?.unwrap();
        assert_eq!(
            pack.read(&row(0, b"abc"), ReadLimits::default(), &mut b)?,
            b"abc"
        );
        assert_eq!(
            pack.read(&row(3, b"def"), ReadLimits::default(), &mut b)?,
            b"def"
        );
        pack.finish(&mut b)?;
        let mut pack = Pack::open(Some(&control), &mut b)?.unwrap();
        assert!(pack
            .read(&row(0, b"xbc"), ReadLimits::default(), &mut b)
            .is_err());
        Ok(())
    }
}
