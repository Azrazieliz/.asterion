//! Between-frame injectivity of the actual editable paint displacement.
//! Independent layers/curves can deliberately occlude each other: this
//! verifies the material coordinate map *within* each bound scope only.
use super::{number, pair, Action, Budget, CurveKey, Effect, Influence, Motion, Range, Result,
    curves};
use crate::{operative::contracts::Rational, owned_mechanics::interval::{rational_clock_key, sine_cosine}};
use serde_json::{json, Value};
use std::{collections::BTreeSet, sync::atomic::AtomicBool};

type XY = [Range; 2];
const ZERO: Range = Range { low: 0., high: 0., defined: true };
const ONE: Range = Range { low: 1., high: 1., defined: true };
const ORIENTATION_FLOOR: f64 = 1e-10;

fn point(x: f64) -> Range { Range::exact(x) }
fn abs(x: Range) -> f64 { x.low.abs().max(x.high.abs()) }
fn hull(a: Range, b: Range) -> Range {
    if !a.defined { return a; }
    if !b.defined { return b; }
    Range::interval(a.low.min(b.low), a.high.max(b.high))
}
fn mix(a: Range, b: Range, t: Range) -> Range { a.add(b.sub(a).mul(t)) }
fn dot(a: XY, b: XY) -> Range { a[0].mul(b[0]).add(a[1].mul(b[1])) }

#[derive(Clone, Copy)]
enum Basis<'a> {
    Harmonic { offset: [f64; 2], terms: &'a [Value] },
    Cubic { controls: &'a [Value] },
}
#[derive(Clone, Copy)]
struct Law<'a> { clock: &'a [Value], phase: Range, period: Range, basis: Basis<'a> }

fn clock(value: &Value) -> Result<Rational> {
    let n = value["numerator"].as_i64().ok_or("E_BINDING: exact source-owned paint clock numerator")?;
    let d = value["denominator"].as_u64().ok_or("E_BINDING: exact source-owned paint clock denominator")?;
    let r = Rational { numerator: n, denominator: d };
    r.validate()?;
    Ok(r)
}

impl<'a> Law<'a> {
    fn new(row: &'a Value) -> Result<Self> {
        let v = &row["continuousDisplacement"];
        let period = v["period"].as_array().filter(|v| v.len() == 2)
            .ok_or("E_BINDING: retain the exact retargeted paint law, not sampled offsets")?;
        let n = period[0].as_i64().filter(|n| *n > 0).ok_or("E_TYPE: positive paint period")?;
        let d = period[1].as_u64().ok_or("E_TYPE: positive paint period denominator")?;
        let period = rational_clock_key(Rational::new(n, d)?);
        if !period.defined || period.low <= 0. { return Err("E_NUMERIC: unresolved exact paint period".into()); }
        let phase = number(&v["phase"])?;
        let phase = point(phase).sub(point(phase.floor()));
        let clock = row["samples"].as_array().ok_or("E_BINDING: exact signed K06 sample clock")?;
        let basis = match v["basis"].as_str() {
            Some("harmonic") => Basis::Harmonic { offset: pair(&v["offset"])?,
                terms: v["harmonics"].as_array().ok_or("E_TYPE: continuous native paint harmonics")? },
            Some("periodic-cubic") => Basis::Cubic { controls: v["controls"].as_array().filter(|v| v.len() >= 4)
                .ok_or("E_TYPE: continuous native paint controls")? },
            _ => return Err("E_SCOPE: unsupported native paint displacement basis".into()),
        };
        Ok(Self { clock, phase, period, basis })
    }

    fn interval(self, frame: usize) -> Result<[Rational; 2]> {
        let p = clock(&self.clock[frame]["time"])?;
        let q = clock(&self.clock[frame + 1]["time"])?;
        if p.numerator < 0 || !p.compare(&q)?.is_lt() {
            return Err("E_BINDING: actual continuous source paint clock is not increasing".into());
        }
        Ok([p, q])
    }

    fn envelope(self, frame: usize, u: Range, b: &mut Budget, c: &AtomicBool) -> Result<XY> {
        let [start,end] = self.interval(frame)?.map(rational_clock_key);
        let phase = mix(start, end, u).div(self.period).add(self.phase);
        if !phase.defined || abs(phase) >= (1_u64 << 49) as f64 {
            return Err("E_NUMERIC: exact native paint phase is outside resolvable represented incidence".into());
        }
        match self.basis {
            Basis::Harmonic { offset, terms } => {
                let mut out = offset.map(point);
                let mut local = phase.sub(point(phase.low.floor()));
                // K06 evaluates each wrapped phase over [0,1), and tau is the
                // exact same binary64 constant as the canonical sampler. A
                // wrap-crossing slab is bounded in its original phase pieces.
                if local.high >= 2. { local = Range::interval(0., 1.); }
                for term in terms {
                    b.charge(32, c)?;
                    let order = term["order"].as_u64().filter(|v| *v > 0 && *v <= (1 << 53))
                        .ok_or("E_TYPE: exact positive paint harmonic order")?;
                    let frequency = point(std::f64::consts::TAU).mul(point(order as f64));
                    let trig = |cos, b: &mut Budget| -> Result<Range> {
                        let head = Range::interval(local.low.clamp(0., 1.), local.high.clamp(0., 1.));
                        let a = sine_cosine(frequency.mul(head), cos, b, c)?;
                        if local.high < 1. { return Ok(a); }
                        let tail = Range::interval(0., local.sub(ONE).high.clamp(0., 1.));
                        Ok(hull(a, sine_cosine(frequency.mul(tail), cos, b, c)?))
                    };
                    let sine = trig(false, b)?;
                    let cosine = trig(true, b)?;
                    let a = pair(&term["sin"])?;
                    let z = pair(&term["cos"])?;
                    for axis in 0..2 {
                        out[axis] = out[axis].add(point(a[axis]).mul(sine)).add(point(z[axis]).mul(cosine));
                    }
                }
                Ok(out)
            }
            Basis::Cubic { controls } => {
                let n = i64::try_from(controls.len())?;
                if n > 1 << 31 { return Err("E_LIMIT: retained editable paint controls".into()); }
                let span = phase.mul(point(n as f64));
                if !span.defined || abs(span) >= (1_u64 << 51) as f64 {
                    return Err("E_NUMERIC: unresolved cyclic paint phase incidence".into());
                }
                let first = span.low.floor() as i64;
                let last = span.high.floor() as i64;
                // At least one representative of every intersected segment;
                // never walk a large number of identical repeated cycles.
                let segments = (last - first + 1).min(n);
                let covers_cycle = last - first + 1 >= n;
                let mut out: Option<XY> = None;
                for si in first..first + segments {
                    b.charge(128, c)?;
                    let u = if covers_cycle { Range::interval(0., 1.) } else {
                        let local = span.sub(point(si as f64));
                        Range::interval(local.low.max(0.), local.high.min(1.))
                    };
                    let p = pair(&controls[(si - 1).rem_euclid(n) as usize])?;
                    let a = pair(&controls[si.rem_euclid(n) as usize])?;
                    let z = pair(&controls[(si + 1).rem_euclid(n) as usize])?;
                    let q = pair(&controls[(si + 2).rem_euclid(n) as usize])?;
                    let observed: XY = std::array::from_fn(|axis| {
                        // Cyclic Catmull--Rom to cubic Bezier. Blend a
                        // restricted subspan by its two directed endpoints
                        // and endpoint tangents, then use its convex hull.
                        let [p, a, z, q] = [p[axis], a[axis], z[axis], q[axis]].map(point);
                        let x = a.add(z.sub(p).div(point(6.)));
                        let y = z.sub(q.sub(a).div(point(6.)));
                        let at = |t: Range| {
                            let (m, n, o) = (mix(a, x, t), mix(x, y, t), mix(y, z, t));
                            let (d, e) = (mix(m, n, t), mix(n, o, t));
                            (mix(d, e, t), e.sub(d))
                        };
                        let (left, v) = at(point(u.low));
                        let (right, w) = at(point(u.high));
                        let width = point(u.high).sub(point(u.low));
                        hull(hull(left, left.add(v.mul(width))), hull(right, right.sub(w.mul(width))))
                    });
                    out = Some(out.map_or(observed, |prior| [hull(prior[0], observed[0]), hull(prior[1], observed[1])]));
                }
                out.ok_or_else(|| "E_NUMERIC: no directed paint control interval".into())
            }
        }
    }
}

fn slope_on(chart: &Influence, probe: f64) -> Range {
    if chart.knots.is_empty() { return point(chart.slope); }
    let i = chart.knots.partition_point(|a| a[0] <= probe).saturating_sub(1).min(chart.knots.len() - 2);
    let [a, u] = chart.knots[i];
    let [z, v] = chart.knots[i + 1];
    point(v).sub(point(u)).div(point(z).sub(point(a)))
}

pub(super) fn chart_slope_hull(chart: &Influence) -> Range {
    if chart.knots.is_empty() { return point(chart.slope); }
    // Use the left represented endpoint to select each segment; a midpoint
    // of adjacent binary64 knots can round to the *other* segment.
    chart.knots[..chart.knots.len() - 1].iter().map(|row| slope_on(chart, row[0]))
        .reduce(hull).unwrap_or(ZERO)
}

struct Driver<'a> {
    chart: &'a Influence,
    law: Law<'a>,
    slope: Range,
}
struct Group<'a> {
    action: Option<&'a Action>,
    hinge: bool,
    drivers: Vec<Driver<'a>>,
    deltas: Vec<XY>,
    bands: Vec<f64>,
    shared_direction: Option<[f64; 2]>,
    max_shift: f64,
}

// Every component of the original authored pose uses the same monotone
// smoothstep. Enclose its actual subinterval, not merely the frame keys.
fn authored_component(action: Option<&Action>, frame: usize, u: Range,
    field: impl Fn(super::Pose) -> f64) -> Range {
    let Some(a) = action else { return ZERO; };
    let (begin, end, left, right) = if (a.start..a.reach).contains(&frame) {
        (a.start, a.reach, 0., field(a.target))
    } else if (a.release..a.end).contains(&frame) {
        (a.release, a.end, field(a.target), field(a.terminal))
    } else {
        return point(if frame < a.start { 0. } else if frame >= a.end { field(a.terminal) } else { field(a.target) });
    };
    let t = point((frame - begin) as f64).add(u).div(point((end - begin) as f64));
    let smooth = |s: f64| {
        let x = point(s.clamp(0., 1.));
        x.square().mul(point(3.).sub(point(2.).mul(x)))
    };
    mix(point(left), point(right), hull(smooth(t.low), smooth(t.high)))
}

impl Group<'_> {
    fn dispatch(&mut self, frame: usize, u: Range, b: &mut Budget, c: &AtomicBool) -> Result<bool> {
        let mut perturbation = ZERO;
        // Match GeometryFrame's composed displacement admission, but on
        // the complete directed clock slab. Uniform translation contributes
        // to the displacement grant even though its Jacobian is zero.
        let norm = |xy: XY, b: &mut Budget| crate::owned_mechanics::interval::sqrt_range(
            xy[0].square().add(xy[1].square()), b, c);
        let mut displacement = norm([
            authored_component(self.action, frame, u, |p| p.x),
            authored_component(self.action, frame, u, |p| p.y)], b)?;
        for (drive, delta) in self.drivers.iter().zip(self.deltas.iter_mut()) {
            b.charge(48, c)?;
            *delta = drive.law.envelope(frame, u, b, c)?;
            let magnitude = norm(*delta, b)?;
            displacement = displacement.add(magnitude.mul(point(drive.chart.extent())));
            if drive.chart.direction != [0., 0.] {
                perturbation = perturbation.add(magnitude.mul(norm(drive.chart.direction.map(point), b)?)
                    .mul(point(abs(drive.slope))));
            }
        }
        if !displacement.defined || displacement.high > self.max_shift { return Ok(false); }
        // Compose true rigid components first. Their singular values are
        // exactly 1 even when a finite hinge angle is not reconstructed by
        // this observer between frames, so the perturbation bound still
        // admits arbitrary supported orientations for small deformations.
        if perturbation.defined && perturbation.high < 1. - ORIENTATION_FLOOR { return Ok(true); }
        let (sin, cos) = if self.hinge {
            // Operative finite K06 already establishes supported continuous
            // hinge intervals. Allow every rigid attitude for this proof.
            (Range::interval(-1., 1.), Range::interval(-1., 1.))
        } else {
            let theta = authored_component(self.action, frame, u, |p| p.angle)
                .mul(point(std::f64::consts::PI).div(point(180.)));
            (sine_cosine(theta, false, b, c)?, sine_cosine(theta, true, b, c)?)
        };
        let rotate_back = |[x, y]: XY| [cos.mul(x).add(sin.mul(y)), cos.mul(y).sub(sin.mul(x))];
        if let Some(direction) = self.shared_direction {
            // For a common material chart, R^-1 F(x) = x + a(g.x).
            // If each band's projected derivative 1+g.a' is positive,
            // g.R^-1 F is strictly increasing in g.x globally. Thus recover
            // g.x first and then x: no local or nonlocal self-fold within a
            // single original painted scope, including across boundaries.
            for probe in &self.bands {
                b.charge(16, c)?;
                let mut det = ONE;
                for (drive, delta) in self.drivers.iter().zip(&self.deltas) {
                    b.charge(16 + u64::from(drive.chart.knots.len().max(1).ilog2()), c)?;
                    det = det.add(dot(direction.map(point), rotate_back(*delta)).mul(slope_on(drive.chart, *probe)));
                }
                if !det.defined || det.low <= ORIENTATION_FLOOR { return Ok(false); }
            }
            return Ok(true);
        }
        // Mixed original chart directions: a positive symmetric part of
        // the rotated Jacobian gives a strongly monotone map. It admits
        // large cooperative stretching without needing the perturbation
        // to be small, and all spatial cells are enclosed simultaneously.
        let (mut aa, mut zz, mut az) = (ONE, ONE, ZERO);
        for (drive, delta) in self.drivers.iter().zip(&self.deltas) {
            b.charge(48, c)?;
            let [x, y] = rotate_back(*delta);
            let [u, v] = drive.chart.direction.map(point);
            aa = aa.add(x.mul(u).mul(drive.slope));
            zz = zz.add(y.mul(v).mul(drive.slope));
            az = az.add(x.mul(v).add(y.mul(u)).mul(drive.slope).mul(point(0.5)));
        }
        let aa = aa.sub(point(ORIENTATION_FLOOR));
        let zz = zz.sub(point(ORIENTATION_FLOOR));
        let determinant = aa.mul(zz).sub(az.square());
        Ok(aa.defined && aa.low > 0. && zz.defined && zz.low > 0. && determinant.defined && determinant.low > 0.)
    }

    fn bind_samples(&self, frame: usize, b: &mut Budget, c: &AtomicBool) -> Result<()> {
        let clock = self.drivers[0].law.interval(frame)?;
        for drive in &self.drivers {
            b.charge(32, c)?;
            if drive.law.interval(frame)? != clock {
                return Err("E_BINDING: cooperating native paint laws do not share the exact emitted clock".into());
            }
            // The analytic field and the rasterizer must be describing one
            // operation. A small numerical comparison allowance accounts
            // for the K06 sample evaluator's ordinary floating arithmetic;
            // it is never credited toward the directed nonfolding margin.
            for k in 0..=1 {
                let observed = pair(&drive.law.clock[frame+k]["value"])?;
                let enclosed = drive.law.envelope(frame, point(k as f64), b, c)?;
                for (value, range) in observed.into_iter().zip(enclosed) {
                    let eps = 2.0e-11 * abs(range).max(1.);
                    if !range.defined || value < range.low - eps || value > range.high + eps {
                        return Err("E_INTEGRITY: actual emitted paint samples disagree with the retained continuous law".into());
                    }
                }
            }
        }
        Ok(())
    }

    fn sweep(&mut self, frame: usize, lo: f64, hi: f64, b: &mut Budget, c: &AtomicBool) -> Result<u64> {
        b.charge(4, c)?;
        if self.dispatch(frame, Range::interval(lo, hi), b, c)? { return Ok(1); }
        // Immediate disproof for a same-chart Jacobian in a strong negative
        // regime is not necessary for soundness. A bounded subdivision
        // preserves unresolved status if strict positivity cannot be shown.
        if hi - lo <= 1. / 4096. {
            return Err(format!("E_UNIDENTIFIED: continuous editable paint nonfolding or composed displacement envelope unresolved in clock interval {frame}").into());
        }
        let mid = 0.5 * (lo + hi);
        Ok(self.sweep(frame, lo, mid, b, c)? + self.sweep(frame, mid, hi, b, c)?)
    }
}

pub(super) fn observe(source: &[Value], raw: &Value, actions: &[Action], motions: &[Motion<'_>],
    frames: usize, sample: Option<usize>, max_shift: f64, b: &mut Budget, c: &AtomicBool) -> Result<Value> {
    b.reserve(1024)?;
    b.with_live_scope(|b| {
        let (start, end) = sample.map_or((0, frames), |k| (k.min(frames), (k + 1).min(frames)));
        let mut laws: Vec<Option<Driver<'_>>> = Vec::new();
        b.reserve((motions.len() as u64).checked_mul(256).ok_or("E_LIMIT: continuous vector law residency")?)?;
        laws.try_reserve_exact(motions.len())?;
        for (i, motion) in motions.iter().enumerate() {
            b.charge(u64::try_from(motion.influence.knots.len())?.saturating_mul(64) + 32, c)?;
            let chart = &motion.influence;
            laws.push(if motion.effect == Effect::Displacement {
                Some(Driver { chart, law: Law::new(&raw[i])?, slope: chart_slope_hull(chart) })
            } else { None });
        }
        let mut scopes = 0usize;
        let mut slabs = 0u64;
        for (layer, value) in source.iter().enumerate() {
            b.charge(motions.len() as u64 + actions.len() as u64 + 1, c)?;
            if !motions.iter().zip(&laws).any(|(m, law)| m.layer == layer && law.is_some()) { continue; }
            b.with_live_scope(|b| {
                let mut seen: BTreeSet<(Vec<usize>, bool)> = BTreeSet::new();
                let mut selected = Vec::new();
                b.reserve((motions.len() as u64).checked_mul(24).ok_or("E_LIMIT: scoped paint lookup residency")?)?;
                selected.try_reserve_exact(motions.len())?;
                let action = actions.iter().find(|a| a.layer == layer);
                let mut belongs = |key: CurveKey, b: &mut Budget| -> Result<()> {
                    selected.clear();
                    let mut hinge = false;
                    for (i, motion) in motions.iter().enumerate() {
                        let lookup = match &motion.scope {
                            super::Scope::Layer => 1,
                            super::Scope::Curves(keys) => u64::from(keys.len().max(1).ilog2()) + 1,
                        };
                        b.charge(lookup, c)?;
                        if motion.layer == layer && motion.scope.contains(key) {
                            if laws[i].is_some() { selected.push(i); }
                            hinge |= motion.effect == Effect::ObservedHinge;
                        }
                    }
                    if selected.is_empty() { return Ok(()); }
                    b.charge((selected.len() as u64).saturating_mul(u64::from(seen.len().max(1).ilog2()) + 2), c)?;
                    b.reserve((selected.len() as u64).checked_mul(8).and_then(|n| n.checked_add(128))
                        .ok_or("E_LIMIT: distinct paint scope residency")?)?;
                    // A distinct rigid law is a distinct deformation proof.
                    // Do not reuse the no-hinge result for a hinged scope.
                    let key = (selected.clone(), hinge);
                    if !seen.insert(key) {
                        b.release((selected.len() as u64)*8+128);
                        return Ok(());
                    }
                    scopes += 1;
                    b.with_live_scope(|b| {
                        b.reserve((selected.len() as u64).checked_mul(192).ok_or("E_LIMIT: directed paint scratch")?)?;
                        let mut drivers = Vec::new(); drivers.try_reserve_exact(selected.len())?;
                        for &i in &selected {
                            let d = laws[i].as_ref().ok_or("E_INVARIANT: exact paint law incidence")?;
                            drivers.push(Driver { chart: d.chart, law: d.law, slope: d.slope });
                        }
                        // Uniform translations do not change the material
                        // Jacobian and must not hide a common nonuniform chart.
                        let chart = drivers.iter().find(|d| d.chart.direction != [0., 0.])
                            .map_or(drivers[0].chart, |d| d.chart);
                        let same = drivers.iter().all(|d| d.chart.direction == [0., 0.] ||
                            (d.chart.direction == chart.direction &&
                            (d.chart.knots.is_empty() || d.chart.origin == chart.origin)));
                        let mut bands = Vec::new();
                        if same {
                            let count = drivers.iter().try_fold(1usize, |n, d| n.checked_add(d.chart.knots.len()))
                                .ok_or("E_LIMIT: joint paint bands")?;
                            b.reserve((count as u64).checked_mul(8).ok_or("E_LIMIT: joint paint bands residency")?)?;
                            bands.try_reserve_exact(count)?;
                            bands.push(0.);
                            for d in &drivers {
                                if d.chart.knots.len() > 2 {
                                    bands.extend(d.chart.knots[1..d.chart.knots.len() - 1].iter().map(|r| r[0]));
                                }
                            }
                            b.charge((bands.len() as u64).saturating_mul(u64::from(bands.len().max(1).ilog2()) + 1), c)?;
                            bands.sort_by(f64::total_cmp);
                            bands.dedup_by(|a, z| a == z);
                        }
                        let len = drivers.len();
                        let mut group = Group { action, hinge, drivers, deltas: vec![[ZERO; 2]; len], bands,
                            shared_direction: same.then_some(chart.direction), max_shift };
                        for frame in start..end {
                            group.bind_samples(frame, b, c)?;
                            slabs = slabs.checked_add(group.sweep(frame, 0., 1., b, c)?)
                                .ok_or("E_LIMIT: retained certified paint slab count")?;
                        }
                        Ok(())
                    })
                };
                for (key, _) in curves(value) { belongs(key, b)?; }
                Ok(())
            })?;
        }
        Ok(json!({"schema":"asterion.native-vector-continuous-paint/1",
            "startInterval":start,"endInterval":end,"scopedDisplacementCombinations":scopes,
            "certifiedSlabs":slabs,
            "predicate":"injective-original-material-coordinate-map-within-each-bound-painted-scope",
            "continuousComposedDisplacementBound":max_shift,
            "uniformDisplacementIncluded":true,
            "scope":"analytic-native-law; independent layer occlusion and raster sampling remain separate"}))
    })
}
