"""Install an independent, explicitly inferred K01 hidden-patch operation."""
from .knowledge_providers import C, G, I, L, Program, R, V, fail, finite, ordinary_contract


def install_surface_completion(assembly, character, authorized):
    source = character.get("nativeSurfaceCompletion")
    if source is None:
        return
    if not isinstance(source, dict) or source.get("schema")!="asterion.character-hidden-surface-policy/1":
        fail("invalid_character_surface_completion", "An occluded patch needs an actual native acquisition policy")
    evidence = source.get("evidence")
    if not isinstance(evidence, list) or not evidence or not set(evidence)<=set(authorized):
        fail("unscoped_character_surface_completion", "Hidden surfaces need exact authorized acquisition and check roots")
    policy={"evidence":evidence}
    for key in ("maximumVertices","maximumFaces","maximumIterations","minimumBoundaryAnchors","maximumValidationPairs"):
        if type(source.get(key)) is not int or source[key]<=0 or key=="minimumBoundaryAnchors" and source[key]<3:
            fail("invalid_character_surface_completion", "A patch needs bounded incidence, iterations and actual boundary support")
        policy[key]=source[key]
    for key in ("maximumEquationErrorMetres","maximumHeldoutErrorMetres","minimumChartEdge"):
        policy[key]=finite(source[key])
        if policy[key]<=0:
            fail("invalid_character_surface_completion", "An actual geometry fit needs positive calibrated tolerances")
    measured=V("measured")
    program=Program(L([("measured",{"op":"geometry.complete-character-surface","request":I("/request"),"policy":C(policy)})],
        R(state=G(measured,"/state"),canonicalMutation=G(measured,"/canonicalMutation"),
            representation=G(measured,"/representation"),diagnostics=measured)))
    assembly.program("character.surface.complete",program,
        ordinary_contract("character","surface-complete",["request"],["state","canonicalMutation","representation","diagnostics"]))
