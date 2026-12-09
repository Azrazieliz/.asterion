"""Future source checks for original angular Motion chart acquisition."""
from asterion.knowledge_motion_native_angles import angle_source_functions


def walk(term):
    if isinstance(term,dict):
        yield term
        for child in term.values():
            yield from walk(child)
    elif isinstance(term,list):
        for child in term:
            yield from walk(child)


def test_quaternion_to_angular_track_owns_the_phase_chart_and_derivative_measurement():
    functions=angle_source_functions({"angularSource":{"maximumQuaternionNormError":1.e-6,
        "maximumPerpendicularQuaternion":1.e-5,"maximumPerpendicularTangent":1.e-4,
        "maximumUnaliasedAnglePerKnot":1.8}})
    measure=list(walk(functions["motion.angle.measure"]))
    rate=list(walk(functions["motion.angle.rate"]))
    assert any(node.get("operator")=="atan2" for node in measure)
    assert any(node.get("path")=="/incoming" for node in measure)
    assert any(node.get("path")=="/outgoing" for node in measure)
    assert any(node.get("path")=="/last" for node in measure)
    assert any(node.get("code")=="actual cubic quaternion tangent leaves the admitted hinge axis" for node in rate)
    assert any(node.get("name")=="motion.angle.quaternion-product" for node in rate)
