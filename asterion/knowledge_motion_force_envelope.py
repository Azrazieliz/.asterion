"""Canonical K06 grant for tapering an externally supplied periodic force."""
from fractions import Fraction

from .owned.contracts import OwnedFault


PORT = "forcePlacementEnvelope"
SCHEMA = "asterion.motion-force-placement-envelope/1"
METHOD = "C1-smoothstep-fade"
KEYS = ("schema", "method", "minimumFadeIn", "minimumFadeOut", "maximumGain", "evidence")


def owned_force_envelope(driver, evidence):
    """Keep this optional and source-owned; a period interval alone is not consent."""
    policy = driver.get(PORT)
    if policy is None:
        return None

    def reject():
        raise OwnedFault("invalid_motion_force_envelope",
            "A phased external force taper needs an actual signed evidence set, exact positive fade minima and admitted attenuation")

    if (not isinstance(policy, dict) or set(policy)!=set(KEYS) or policy["schema"]!=SCHEMA or policy["method"]!=METHOD
        or driver.get("representation")!="native-2d" or driver.get("effect")!="force" or driver.get("composition")!="additive"
        or driver.get("basis") not in ("harmonic","periodic-cubic") or driver.get("stateLaw") is not None
        or driver.get("observationPlan") is not None or driver.get("periodInterval") is None):
        reject()
    roots = policy["evidence"]
    gain = policy["maximumGain"]
    admitted_roots = {record["root"] for record in evidence}
    if (not isinstance(roots,list) or not roots or any(not isinstance(root,str) or not root or root not in admitted_roots for root in roots)
        or len(roots)!=len(set(roots)) or type(gain) not in (int,float) or not 0<gain<=1):
        reject()

    def exact_seconds(name):
        row = policy[name]
        if (not isinstance(row,dict) or set(row)!={"numerator","denominator"}
            or type(row["numerator"]) is not int or type(row["denominator"]) is not int
            or not 0<row["numerator"]<2**63 or not 0<row["denominator"]<2**64):
            reject()
        rational = Fraction(row["numerator"],row["denominator"])
        return {"numerator":rational.numerator,"denominator":rational.denominator}

    return {**policy,"minimumFadeIn":exact_seconds("minimumFadeIn"),"minimumFadeOut":exact_seconds("minimumFadeOut")}
