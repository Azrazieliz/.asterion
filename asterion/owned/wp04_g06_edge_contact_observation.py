"""Independent exact continuous two-seat edge contact on original affine surfaces.

The enrolled case can translate a finite rigid support, with two distinct
compressive loads and optional common directed Coulomb slip. Inspect the
actual retained circuit, not a native solver's claim that its constraints
passed. Pressure or center of pressure is not identified.
"""
from fractions import Fraction
from itertools import product

from .conformance import rational, reserved
from .wp04_continuous_observation import _checked, _cubic, _number, fail
from .wp04_g06_swept_observation import (
    _dot, _gap_curves, _gap_proved, _pair_points, _partition, _policy, _subtract,
)
from .wp04_depth_observation import cross, dot, sub


def _vector(value):
    if not isinstance(value, list) or len(value) != 3:
        fail("G06 edge contact needs actual finite world directions")
    return tuple(_checked(rational(v)) if isinstance(v,(dict,list)) else _number(v) for v in value)


def validate_edge_case(policy, motion):
    keys = {"sweep", "body", "support", "lanes", "normal", "slip", "coefficient"}
    if not isinstance(policy, dict) or set(policy) != keys:
        fail("G06 edge contact needs an independently frozen finite load and clearance scope")
    _policy(policy["sweep"])
    if policy["sweep"]["contacts"]:
        fail("continuous loaded edge witnesses cannot be replaced with a few timed collision keys")
    for role in ("body", "support"):
        value = policy[role]
        if (not isinstance(value, dict) or set(value) != {"component", "triangle"} or not isinstance(value["component"], str)
                or not value["component"] or type(value["triangle"]) is not int or value["triangle"] < 0):
            fail("exact original oriented body and support triangle identities are required")
    body, support = (policy[role]["component"] for role in ("body", "support"))
    if body == support or [body,support] not in policy["sweep"]["componentPairs"]:
        fail("the original body/support pair must be inside the complete independent facet scope")
    lanes = policy["lanes"]
    if (not isinstance(lanes, list) or len(lanes) != 2 or any(not isinstance(lane, dict) or set(lane) != {"constraint", "corner"}
            or not isinstance(lane["constraint"], str) or not lane["constraint"] or type(lane["corner"]) is not int
            or not 0 <= lane["corner"] < 3 for lane in lanes)
            or len({lane["constraint"] for lane in lanes}) != 2 or lanes[0]["corner"] >= lanes[1]["corner"]):
        fail("a real edge has two ordered distinct material corners and independent load identities")
    n, t, mu = _vector(policy["normal"]), _vector(policy["slip"]), _number(policy["coefficient"])
    if dot(n,n) != 1 or mu < 0 or (mu and (dot(t,t)!=1 or dot(n,t)!=0)) or (not mu and t!=(0,0,0)):
        fail("actual geometric and material axes need an independently normalized compatible directional cohort")
    if (motion.get("trajectory",{}).get("interpolation") not in ("linear","cubic-hermite")
            or any(motion.get(key) is not None for key in ("potentialRoot","massMatrix","viscousMetric","liquidChannel","initialContactImpact"))
            or motion.get("fixed") or not isinstance(motion.get("steps"), list)
            or any(step.get("forceRoots") is not None or step.get("boundaryContactImpact") is not None
                or step.get("damping") != 0 for step in motion["steps"])):
        fail("independent force oracle requires an actual affine inertial contact law without other unknown force sources")
    constraints = motion.get("constraints")
    if not isinstance(constraints,list) or len(constraints)!=2 or not all(isinstance(row,dict) for row in constraints):
        fail("two separately identifiable original compressive seats are required, not interchangeable multipliers")
    by_id = {row["id"]: row for row in constraints}
    for lane in lanes:
        row = by_id.get(lane["constraint"],{})
        friction = row.get("friction",{})
        anchors = friction.get("geometryAnchors",{})
        first = anchors.get("first",{}) if isinstance(anchors,dict) else {}
        second = anchors.get("second",{}) if isinstance(anchors,dict) else {}
        if (row.get("kind")!="nonnegative" or row.get("unit")!="m" or row.get("compliance")!=0
                or row.get("normalDampingNewtonSecondsPerMetre",0)!=0 or row.get("prescribedCompliance") is not None
                or friction.get("coefficient")!=policy["coefficient"] or friction.get("compliance")!=0
                or any(second.get(key)!=value for key,value in policy["support"].items())
                or first!={**policy["body"],"barycentric":[1 if index==lane["corner"] else 0 for index in range(3)]}):
            fail("signed native constraints must bind the same two independent original edge corners and finite support material")
    return n,t,mu


def _sub_aff(a,b):
    return a[0]-b[0],{i:x for i in a[1].keys()|b[1].keys() if (x:=a[1].get(i,0)-b[1].get(i,0))}


def _combine(axis,point):
    terms = {}
    for coefficient, (_,row) in zip(axis,point,strict=True):
        for i,v in row.items():
            terms[i] = _checked(terms.get(i,0)+coefficient*v)
    return sum(coefficient*row[0] for coefficient,row in zip(axis,point,strict=True)), {i:v for i,v in terms.items() if v}


def _diff(a,b):
    return tuple(_sub_aff(x,z) for x,z in zip(a,b,strict=True))


def _poly(value, old, new, dt, mode, budget):
    if mode == "cubic-hermite":
        return _cubic(value,old,new,dt,budget)
    offset,linear = value
    budget.charge(work=64+16*len(linear))
    a,z = (offset+sum(w*_number(state["coordinates"][i]) for i,w in linear.items()) for state in (old,new))
    return (a,_checked((2*a+z)/3),_checked((a+2*z)/3),z)


def _derivative(poly,dt):
    return tuple(_checked((len(poly)-1)*(z-a)/dt) for a,z in zip(poly,poly[1:]))


def _half(poly):
    left,right = [poly[0]],[poly[-1]]
    while len(poly)>1:
        poly=tuple(_checked((a+z)/2) for a,z in zip(poly,poly[1:]))
        left.append(poly[0]);right.append(poly[-1])
    return tuple(left),tuple(reversed(right))


def _strict(poly,depth,visit):
    visit()
    if min(poly)>0:
        return
    if poly[0] <= 0 or poly[-1] <= 0 or depth==0:
        fail("G06 actual edge lacks positive whole-interval finite clearance, support occupancy or common slip")
    for half in _half(poly):
        _strict(half,depth-1,visit)


def _encloses(row,polynomial,left,right):
    if not isinstance(row,list) or len(row)!=2:
        return False
    lower,upper=map(_number,row)
    return all(lower<=polynomial[0]+u*(polynomial[1]-polynomial[0])<=upper for u in (left,right))


def observe_edge_contact(construction, original_motion, policy, budget):
    n,t,mu = validate_edge_case(policy, original_motion)
    solved, timeline = construction["mechanicalResult"],construction["scene"]["timeline"]
    trajectory,geometry=timeline["coordinatePath"],solved["collisionGeometry"]
    bindings=trajectory["bindings"]
    steps=original_motion["steps"]
    mode=trajectory["interpolation"]
    states=trajectory["states"]
    clocks=list(map(rational,timeline["times"]))
    frames=solved["frames"]
    expected=[Fraction(0),*(rational(step["time"]) for step in steps)]
    if (clocks!=expected or len(frames)!=len(steps) or len(states)!=len(clocks) or not bindings
            or bindings!=original_motion["bindings"] or mode!=original_motion["trajectory"]["interpolation"]
            or states[0]["coordinates"]!=original_motion["initialCoordinates"]
            or states[0]["velocity"]!=original_motion["initialVelocity"]
            or any(a["coordinates"]!=b["coordinates"] or a["velocity"]!=b["velocity"]
                for a,b in zip(states,[solved["initial"],*(row["state"] for row in frames)],strict=True))
            or any(row.get("outgoingVelocity",row["velocity"])!=row["velocity"] or len(row["coordinates"])!=len(bindings)
                or len(row["velocity"])!=len(bindings) for row in states)
            or any(binding["unit"]!="m" for binding in bindings) or original_motion["forceUnits"]!=["N"]*len(bindings)
            or geometry["frame"]!=construction["scene"]["frame"]):
        fail("original authored inertial clocks and observed mechanics/render states must agree without a hidden impulse")
    raw_mass=original_motion["inverseMass"]
    raw_mass=raw_mass.get("diagonal") if isinstance(raw_mass,dict) else raw_mass
    if not isinstance(raw_mass,list) or len(raw_mass)!=len(bindings) or any(_number(value)<=0 for value in raw_mass):
        fail("independent finite reaction replay requires the actual positive diagonal metric")
    inverse_mass=tuple(map(_number,raw_mass))
    sweep=policy["sweep"]
    body,support=(policy[r]["component"] for r in ("body","support"))
    body_face,support_face=(policy[r]["triangle"] for r in ("body","support"))
    contact=(body,support,body_face,support_face)
    cells=checked=0
    def visit():
        nonlocal cells
        cells+=1
        budget.charge(work=192)
        if cells>sweep["maximumCells"]:
            fail("G06 exact finite edge and remaining facet proof exceeds the frozen cell grant")

    with reserved(budget,sweep["maximumVertices"]*(2048+len(bindings)*768)+sweep["maximumTriangles"]*1024
                  +sweep["maximumPairs"]*512+(sweep["maximumDepth"]+1)*2**19):
        parts, points = _pair_points(geometry,bindings,sweep,budget)
        if body_face not in parts[body] or support_face not in parts[support]:
            fail("actual signed original support incidence is incomplete")
        body_vertices=parts[body][body_face]
        face=parts[support][support_face]
        a,z,q=(points[i] for i in face)
        e1,e2=_diff(z,a),_diff(q,a)
        if any(terms for _,terms in (*e1,*e2)):
            fail("retained finite support is not the measured rigid translating material plane")
        e1,e2=(tuple(v[0] for v in edge) for edge in (e1,e2))
        oriented=cross(e1,e2)
        area2=dot(oriented,n)
        if area2<=0 or any(cross(oriented,n)):
            fail("independent oriented original support face is degenerate or not the signed material normal")
        corners=[row["corner"] for row in policy["lanes"]]
        remainders=set(range(3))-set(corners)
        remainder,=remainders
        relatives=[_diff(points[i],a) for i in body_vertices]
        wrench=tuple(x-mu*y for x,y in zip(n,t,strict=True))
        gradients=[_combine(wrench,relatives[i])[1] for i in corners]
        minor=next(((i,j) for i,j in product(range(len(bindings)),repeat=2) if i<j and
            gradients[0].get(i,0)*gradients[1].get(j,0)!=gradients[0].get(j,0)*gradients[1].get(i,0)), None)
        budget.charge(work=64*len(bindings)**2)
        if minor is None:
            fail("two claimed independent edge loads are mechanically aliased")
        i,j=minor
        u,v,w,x=(gradients[k].get(axis,0) for k,axis in ((0,i),(1,i),(0,j),(1,j)))
        det=u*x-v*w
        facets=geometry["triangles"]
        ids={(part,row["source"]["triangle"]):idx for idx,row in enumerate(facets)
             if (part:=row["source"]["component"]) in (body,support)}
        pair={ids[(body,body_face)],ids[(support,support_face)]}
        kind="exact-two-lane-original-edge-"+("coulomb" if mu else "normal")+"-resultant"
        loads_count=0
        for k,(old,new,step,frame,definition) in enumerate(zip(states[:-1],states[1:],steps,frames,solved["definitions"],strict=True)):
            dt=clocks[k+1]-clocks[k]
            if (dt<=0 or definition["forces"]!=step["forces"] or len(step["forces"])!=len(bindings)
                    or rational(frame["integration"]["sourceClock"]["start"])!=clocks[k]
                    or rational(frame["integration"]["sourceClock"]["end"])!=clocks[k+1]):
                fail("independent original edge load discarded a physical force input or source interval")
            lowered={item["id"]:item for item in definition["constraints"]}
            for lane in policy["lanes"]:
                actual=lowered.get(lane["constraint"],{}).get("friction",{}).get("geometryBinding",{})
                if (actual.get("frame")!="world" or actual.get("units")!="m" or actual.get("normal")!="oriented-second-face"
                        or actual.get("first")!=policy["body"] or actual.get("second")!=policy["support"]
                        or actual.get("anchors",{}).get("first")!={**policy["body"],
                            "barycentric":[1 if a==lane["corner"] else 0 for a in range(3)]}):
                    fail("actual ordinary E04 lowering changed a material contact anchor or its oriented world authority")
            positive=lambda polynomial:_strict(polynomial,sweep["maximumDepth"],visit)
            poly=lambda expr:_poly(expr,old,new,dt,mode,budget)
            for corner in corners:
                rel=relatives[corner]
                if any(poly(_combine(n,rel))):
                    fail("actual original vertex leaves or crosses the support plane between keys")
                bary_z=poly(_combine(cross(e2,n),rel));bary_q=poly(_combine(cross(n,e1),rel))
                positive(bary_z);positive(bary_q)
                positive(tuple(area2-x-y for x,y in zip(bary_z,bary_q,strict=True)))
                if mu:
                    across=cross(n,t)
                    if any(_derivative(poly(_combine(across,rel)),dt)):
                        fail("two actual material slip directions are incompatible, not one whole-edge Coulomb law")
                    positive(_derivative(poly(_combine(t,rel)),dt))
            positive(poly(_combine(n,relatives[remainder])))
            edge=tuple(poly(expr) for expr in _diff(points[body_vertices[corners[1]]],points[body_vertices[corners[0]]]))
            positive(_dot(edge,edge))
            demands=[]
            for a,(inv,force) in enumerate(zip(inverse_mass,step["forces"],strict=True)):
                acceleration=_derivative(_derivative(poly((0,{a:1})),dt),dt)
                demands.append(tuple(_checked(c/inv-_number(force)) for c in acceleration))
            load0=tuple(_checked((a*x-b*v)/det) for a,b in zip(demands[i],demands[j],strict=True))
            load1=tuple(_checked((u*b-w*a)/det) for a,b in zip(demands[i],demands[j],strict=True))
            if min((*load0,*load1))<=0 or any(req!=tuple(gradients[0].get(d,0)*a+gradients[1].get(d,0)*b
                    for a,b in zip(load0,load1,strict=True)) for d,req in enumerate(demands)):
                fail("independently recovered positive edge loads do not balance every real inertial coordinate")
            force_proof=frame["continuousVerification"]["continuousManifoldForceBalance"]
            if force_proof["state"]!="proved" or force_proof["solverMultipliersUsed"] is not False or force_proof["coverageComplete"] is not True:
                fail("native work proof must expose recovered original loads, not a solver-only success")
            cursor=Fraction(0)
            for cell in force_proof["intervals"]:
                visit()
                left,right=map(_number,cell["parameter"])
                rows={row["constraint"]:row for row in cell["actualFiniteLoadSupport"]}
                if left!=cursor or not left<right<=1 or len(rows)!=2 or len(cell["actualFiniteLoadSupport"])!=2:
                    fail("native load observation omits part of the continuous source clock or aliases reactions")
                for lane,recovered in zip(policy["lanes"],(load0,load1),strict=True):
                    row=rows.get(lane["constraint"],{})
                    if (row.get("kind")!=kind or set(row.get("actualTriangles",()))!=pair or row.get("pressureDistributionIdentified") is not False
                            or row.get("combinedNormalReactionGroup") is not None or row.get("certifiedGeometricOverlapAreaSquareMetres") is not None
                            or not _encloses(row.get("normalLoadNewtons"),recovered,left,right)
                            or (mu and row.get("wholeEdgeCompatibleCoulombProved") is not True)):
                        fail("actual finite native reaction does not enclose the independently recovered edge load")
                    loads_count+=1
                cursor=right
            if cursor!=1:
                fail("actual native force coverage is incomplete")
            paths={idx:tuple(poly(e) for e in point) for idx,point in points.items()}
            def prove(a,b,depth):
                visit()
                if any(_gap_proved(gap,allow_start=False,allow_end=False) for gap in _gap_curves(a,b,budget)):
                    return
                if not depth:
                    fail("a non-contact original facet pair crosses or has unproved clearance between native keys")
                for x,y in zip(_partition(a),_partition(b),strict=True):
                    prove(x,y,depth-1)
            for left,right in sweep["componentPairs"]:
                for (a,x),(z,y) in product(parts[left].items(),parts[right].items()):
                    checked+=1
                    if checked>sweep["maximumPairs"]:
                        fail("G06 full original facet incidence exceeds the predeclared pair budget")
                    if (left,right,a,z)!=contact:
                        prove([paths[i] for i in x],[paths[i] for i in y],sweep["maximumDepth"])
    return {"actualCheckedFacetIntervals":checked,"actualCoupledLoadRows":loads_count,"actualIndependentEdgeIntervals":len(steps),
            "actualCoulombIntervals":len(steps) if mu else 0,"actualAdaptiveAxisCells":cells}
