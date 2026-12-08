//! Metered fixed-clock sample similarity. This compares actual signal shapes,
//! not Artist identity, genre, pitch transposition or perceptual originality.
use super::{amount, number, size, AtomicBool, Budget, Result, Signal, Value, json};

#[derive(Clone, Copy, PartialEq)]
struct Geometry { rate: usize, window: usize, hop: usize, bins: usize }
impl Geometry {
    fn parse(value: &Value, plan: &Value) -> Result<Self> {
        let geometry = Self {
            rate: size(&value["sampleRate"])?, window: size(&value["windowSamples"])?,
            hop: size(&value["hopSamples"])?, bins: size(&value["bins"])?,
        };
        if geometry.rate == 0 || geometry.window == 0 || geometry.window > size(&plan["maximumSamples"])?
            || geometry.hop == 0 || geometry.hop > geometry.window || geometry.bins < 3
            || geometry.bins > geometry.window || geometry.window % geometry.bins != 0
            || geometry.bins > size(&plan["maximumFingerprintBins"])?
        { return Err("E_TYPE: admitted musical fingerprint timebase and bins".into()); }
        Ok(geometry)
    }
    fn count(self, samples: usize) -> usize {
        if samples < self.window { 0 } else { (samples - self.window) / self.hop + 1 }
    }
    fn value(self) -> Value {
        json!({"sampleRate":self.rate, "windowSamples":self.window, "hopSamples":self.hop, "bins":self.bins})
    }
}

fn base_signal(value: &Value, plan: &Value, budget: &mut Budget, cancel: &AtomicBool) -> Result<Signal> {
    let shape = value["shape"].as_array().filter(|shape| shape.len() == 3).ok_or("E_TYPE: fingerprint sound extent")?;
    if size(&shape[1])? > size(&plan["maximumFingerprintChannels"])? || size(&shape[2])? > size(&plan["maximumSamples"])? {
        return Err("E_RESOURCE_EXHAUSTED: music fingerprint input extent".into());
    }
    Signal::read(value, budget, cancel)
}

fn normalized(signal: &Signal, channel: usize, offset: usize, geometry: Geometry,
    floor: f64, bins: &mut [f64], budget: &mut Budget, cancel: &AtomicBool) -> Result<bool>
{
    budget.charge(u64::try_from(geometry.window)?.checked_add(u64::try_from(geometry.bins)? * 4)
        .ok_or("E_LIMIT: fingerprint frame work")?, cancel)?;
    let stride = geometry.window / geometry.bins;
    for (index, bin) in bins.iter_mut().enumerate() {
        let begin = offset + index * stride;
        let mut sum = 0.0;
        for i in begin..begin + stride { sum += signal.value(channel, i); }
        *bin = sum / stride as f64;
    }
    let mean: f64 = bins.iter().sum::<f64>() / geometry.bins as f64;
    for bin in bins.iter_mut() { *bin -= mean; }
    let length: f64 = bins.iter().map(|bin| bin * bin).sum::<f64>().sqrt();
    if !length.is_finite() { return Err("E_NUMERIC: finite fingerprint frame".into()); }
    if length <= floor * (geometry.bins as f64).sqrt() { return Ok(false); }
    for bin in bins.iter_mut() { *bin /= length; }
    Ok(true)
}

fn floor(value: &Value) -> Result<f64> {
    let value = number(value)?;
    if value <= 0.0 { return Err("E_TYPE: musical fingerprint needs a calibrated amplitude floor".into()); }
    Ok(value)
}

fn proposed_extent(geometry: Geometry, samples: usize, plan: &Value) -> Result<usize> {
    let frames = geometry.count(samples);
    if frames > size(&plan["maximumFingerprintWindows"])? {
        return Err("E_RESOURCE_EXHAUSTED: musical fingerprint window grant".into());
    }
    Ok(frames)
}

pub(super) fn observe(plan: &Value, inputs: &Value, budget: &mut Budget, cancel: &AtomicBool) -> Result<Value> {
    let before = budget.live_bytes;
    let result = observe_inner(plan, inputs, budget, cancel);
    if result.is_err() { budget.live_bytes = before; }
    result
}

fn observe_inner(plan: &Value, inputs: &Value, budget: &mut Budget, cancel: &AtomicBool) -> Result<Value> {
    let geometry = Geometry::parse(&inputs["geometry"], plan)?;
    if size(&inputs["sampleRate"])? != geometry.rate { return Err("E_INTEGRITY: observed original and fingerprint sample clock differ".into()); }
    let floor = floor(&inputs["amplitudeFloor"])?;
    let signal = base_signal(&inputs["signal"], plan, budget, cancel)?;
    let frames = proposed_extent(geometry, signal.samples, plan)?;
    if frames == 0 { return Err("E_RANGE: original is shorter than one musical fingerprint frame".into()); }
    let scalars = signal.channels.checked_mul(frames).and_then(|n| n.checked_mul(geometry.bins + 3)).ok_or("E_LIMIT: fingerprint output extent")?;
    budget.reserve(amount(scalars, std::mem::size_of::<Value>() * 2 + 8)?)?;
    let buf_size = amount(geometry.bins, 8)?;
    budget.reserve(buf_size)?;
    let mut buffer = vec![0.0; geometry.bins];
    let mut channels = Vec::with_capacity(signal.channels);
    let mut non_silent = 0usize;
    for channel in 0..signal.channels {
        let mut features = Vec::with_capacity(frames);
        for frame in 0..frames {
            let present = normalized(&signal, channel, frame * geometry.hop, geometry, floor, &mut buffer, budget, cancel)?;
            if present { non_silent += 1; features.push(json!(buffer)); } else { features.push(Value::Null); }
        }
        channels.push(Value::Array(features));
    }
    let result = json!({"schema":"asterion.native-sample-fingerprint/1","geometry":geometry.value(),
        "startSample":0,"samples":signal.samples,"amplitudeFloor":floor,"channels":channels,"nonSilentFrames":non_silent,
        "scope":"original-clock-gain-and-polarity-tolerant-sample-shape","perceptualOriginality":"unverified"});
    budget.release(buf_size);
    signal.release(budget);
    Ok(json!({"fingerprint":result}))
}

#[derive(Clone, Copy, Default)]
struct Run { direct: usize, inverted: usize }

fn compare_track(plan: &Value, candidate: &Signal, candidate_channel: usize, source: &[Value], frames: usize,
    geometry: Geometry, floor: f64, threshold: f64, budget: &mut Budget, cancel: &AtomicBool)
    -> Result<(usize, usize, usize, bool)>
{
    let source_windows = source.len();
    let allocation = amount(source_windows, std::mem::size_of::<Run>())?
        .checked_add(amount(geometry.bins, 8)?).ok_or("E_LIMIT: sample fingerprint comparison scratch")?;
    budget.reserve(allocation)?;
    let result = (||{
        let mut rolling = vec![Run::default(); source_windows];
        let mut buffer = vec![0.0; geometry.bins];
        let mut best = (0, 0, 0, false);
        if source_windows > size(&plan["maximumFingerprintWindows"])? { return Err("E_RESOURCE_EXHAUSTED: source music fingerprint windows".into()); }
        for i in 0..frames {
            let present = normalized(candidate, candidate_channel, i * geometry.hop, geometry, floor, &mut buffer, budget, cancel)?;
            budget.charge(u64::try_from(source_windows)?, cancel)?;
            if !present { rolling.fill(Run::default()); continue; }
            for j in (0..source_windows).rev() {
                let previous = if j > 0 { rolling[j - 1] } else { Run::default() };
                let Some(features) = source[j].as_array() else { rolling[j] = Run::default(); continue; };
                budget.charge(u64::try_from(geometry.bins)?, cancel)?;
                let mut dot = 0.0;
                for (value, feature) in buffer.iter().zip(features) { dot += *value * number(feature)?; }
                let direct = if dot >= threshold { previous.direct + 1 } else { 0 };
                let inverted = if dot <= -threshold { previous.inverted + 1 } else { 0 };
                rolling[j] = Run { direct, inverted };
                let run = direct.max(inverted);
                if run > best.0 { best = (run, i + 1 - run, j + 1 - run, inverted > direct); }
            }
        }
        Ok(best)
    })();
    budget.release(allocation);
    result
}

pub(super) fn verify(plan: &Value, inputs: &Value, budget: &mut Budget, cancel: &AtomicBool) -> Result<Value> {
    let before = budget.live_bytes;
    let result = verify_inner(plan, inputs, budget, cancel);
    if result.is_err() { budget.live_bytes = before; }
    result
}

fn verify_inner(plan: &Value, inputs: &Value, budget: &mut Budget, cancel: &AtomicBool) -> Result<Value> {
    let rate = size(&inputs["sampleRate"])?;
    let evidence = inputs["references"].as_array().ok_or("E_TYPE: acquired musical fingerprint references")?;
    if evidence.len() > size(&plan["maximumFingerprints"])? { return Err("E_RESOURCE_EXHAUSTED: musical fingerprint count".into()); }
    let maximum_channels = size(&plan["maximumFingerprintChannels"])?;
    let candidate = base_signal(&inputs["signal"], plan, budget, cancel)?;
    let mut compared = 0usize;
    let mut unmatched_clock = 0usize;
    let mut unobservable = 0usize;
    let mut matches = Vec::new();
    for row in evidence {
        budget.charge(1, cancel)?;
        if row["kind"] != "sample-fingerprint" { return Err("E_TYPE: musical sample fingerprint reference".into()); }
        let trace = &row["fingerprint"];
        if trace["schema"] != "asterion.native-sample-fingerprint/1" || trace["startSample"] != 0 {
            return Err("E_TYPE: actual origin-zero musical sample fingerprints".into());
        }
        let identity = row["id"].as_str().filter(|id| !id.is_empty()).ok_or("E_TYPE: source fingerprint identity")?;
        let calibration = row["calibration"].as_str().filter(|id| !id.is_empty()).ok_or("E_TYPE: actual sample similarity calibration")?;
        let source_root = row["source"].as_str().filter(|id| !id.is_empty()).ok_or("E_TYPE: sample fingerprint original pin")?;
        let geometry = Geometry::parse(&trace["geometry"], plan)?;
        if geometry.rate != rate { unmatched_clock += 1; continue; }
        let bound = proposed_extent(geometry, size(&trace["samples"])?, plan)?;
        let threshold = number(&row["minimumCorrelation"])?;
        let salient = size(&row["minimumConsecutiveWindows"])?;
        if threshold <= 0.0 || threshold > 1.0 || salient < 2 || salient > bound {
            return Err("E_TYPE: actual calibrated near-reuse duration and correlation".into());
        }
        let frames = proposed_extent(geometry, candidate.samples, plan)?;
        let floor = floor(&trace["amplitudeFloor"])?;
        let tracks = trace["channels"].as_array().filter(|rows| !rows.is_empty() && rows.len() <= maximum_channels)
            .ok_or("E_TYPE: sample fingerprint channels")?;
        let mut has_salient_source = false;
        for track in tracks {
            let features = track.as_array().filter(|features| features.len() == bound).ok_or("E_TYPE: exact retained original window extent")?;
            budget.charge(u64::try_from(features.len())?, cancel)?;
            let mut active = 0usize;
            for feature in features {
                let Some(vector) = feature.as_array() else {
                    if !feature.is_null() { return Err("E_TYPE: unavailable fingerprint frame".into()); }
                    active = 0; continue;
                };
                if vector.len() != geometry.bins { return Err("E_TYPE: actual fingerprint bin count".into()); }
                budget.charge(u64::try_from(vector.len())?, cancel)?;
                let mut norm = 0.0; let mut mean = 0.0;
                for value in vector { let value = number(value)?; norm += value * value; mean += value; }
                if (norm - 1.0).abs() > 1e-8 || mean.abs() > 1e-8 { return Err("E_INTEGRITY: normalized source fingerprint".into()); }
                active += 1;
                has_salient_source |= active >= salient;
            }
        }
        if !has_salient_source || frames < salient { unobservable += 1; continue; }
        compared += 1;
        for (original_channel, track) in tracks.iter().enumerate() {
            let features = track.as_array().ok_or("E_TYPE: original fingerprint track")?;
            for candidate_channel in 0..candidate.channels {
                let (length, generated_start, original_start, inverted) =
                    compare_track(plan, &candidate, candidate_channel, features, frames, geometry, floor, threshold, budget, cancel)?;
                if length >= salient {
                    let metadata_len = identity.len().checked_add(calibration.len()).and_then(|n| n.checked_add(source_root.len()))
                        .ok_or("E_LIMIT: native fingerprint match description")?;
                    budget.reserve(4096u64.checked_add(amount(metadata_len, 4)?)
                        .ok_or("E_LIMIT: native fingerprint match description")?)?;
                    matches.push(json!({"fingerprint":identity,"source":source_root,"calibration":calibration,
                        "originalChannel":original_channel,"candidateChannel":candidate_channel,"firstSourceSample":original_start * geometry.hop,
                        "firstCandidateSample":generated_start * geometry.hop,"consecutiveWindows":length,
                        "sampleSpan":(length - 1) * geometry.hop + geometry.window,"sampleRate":rate,"inverted":inverted,
                        "minimumCorrelation":threshold}));
                }
            }
        }
    }
    candidate.release(budget);
    Ok(json!({"measurement":{"matches":matches,"veto":!matches.is_empty(),"compared":compared,
        "differentSampleClock":unmatched_clock,"noObservableSpan":unobservable,"scope":"bounded-calibrated-original-clock-sample-shape",
        "acceptedPerceptualOriginality":false}}))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn signal(samples: &[f64]) -> Value { json!({"shape":[1,1,samples.len()],"values":samples}) }
    fn fixture() -> (Value, Value, Vec<f64>) {
        let plan = json!({"maximumSamples":128,"maximumFingerprintBins":16,"maximumFingerprintChannels":2,
            "maximumFingerprintWindows":32,"maximumFingerprints":4});
        let original = vec![0.2,-0.2,0.2,-0.2, 0.3,0.3,-0.3,-0.3, -0.5,0.5,0.5,-0.5];
        let observation = json!({"sampleRate":1000,"signal":signal(&original),"amplitudeFloor":0.001,
            "geometry":{"sampleRate":1000,"windowSamples":4,"hopSamples":4,"bins":4}});
        (plan, observation, original)
    }

    #[test]
    fn identifiable_reuse_is_detected_on_the_actual_shifted_rescaled_pcm() -> Result<()> {
        let (plan, source, original) = fixture();
        let cancel = AtomicBool::new(false);
        let mut budget = Budget::new(1 << 20, 1_000_000);
        let trace = observe(&plan, &source, &mut budget, &cancel)?["fingerprint"].clone();
        let mut generated = vec![0.0; 4];
        generated.extend(original.iter().map(|sample: &f64| -0.73 * *sample + 0.05));
        let evidence = json!({"kind":"sample-fingerprint","fingerprint":trace,"source":"known-fixture-original",
            "id":"fixture","calibration":"independent-threshold-fixture","minimumCorrelation":0.995,"minimumConsecutiveWindows":3});
        let query = |rate, signal_values: &[f64]| json!({"sampleRate":rate,"signal":signal(signal_values),"references":[evidence]});
        let result = verify(&plan, &query(1000, &generated), &mut budget, &cancel)?;
        assert_eq!(result["measurement"]["veto"], true);
        assert_eq!(result["measurement"]["matches"][0]["firstCandidateSample"], 4);
        assert_eq!(result["measurement"]["matches"][0]["sampleSpan"], 12);
        assert_eq!(result["measurement"]["matches"][0]["inverted"], true);

        generated[8..12].copy_from_slice(&[-0.1,0.1,-0.1,0.1]);
        let different = verify(&plan, &query(1000, &generated), &mut budget, &cancel)?;
        assert_eq!(different["measurement"]["veto"], false);
        assert_eq!(different["measurement"]["compared"], 1);
        let incompatible = verify(&plan, &query(2000, &generated), &mut budget, &cancel)?;
        assert_eq!(incompatible["measurement"]["differentSampleClock"], 1);
        assert_eq!(incompatible["measurement"]["compared"], 0);
        assert_eq!(incompatible["measurement"]["acceptedPerceptualOriginality"], false);
        Ok(())
    }

    #[test]
    fn failed_observation_releases_live_scratch_without_erasing_spent_work() -> Result<()> {
        let (plan, source, _) = fixture();
        let cancel = AtomicBool::new(false);
        let mut budget = Budget::new(1 << 20, 16);
        budget.reserve(64)?;
        assert!(observe(&plan, &source, &mut budget, &cancel).is_err());
        assert_eq!(budget.live_bytes, 64);
        assert!(budget.peak_bytes > budget.live_bytes);
        assert!(budget.work > 0);
        Ok(())
    }
}
