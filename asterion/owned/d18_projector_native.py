"""Ordinary E09-owned D18 hypotheses and exact protected instrument routes.

These build source only. The independent learning release remains responsible
for actual score, protected strata, timing claims, promotion and rollback.
"""
from ..knowledge_providers import G, I, C, Program, R, T, Q, ordinary_contract
from .contracts import OwnedFault

OPERATION = "creator.contact.project-affine-rows"


def candidate_definition(*, adaptive_schur):
    """Build the signed portable body for the stable or strictly guarded branch."""
    if type(adaptive_schur) is not bool:
        raise OwnedFault("incomplete_worked_fixture", "Select the exact independent stable or guarded hypothesis")
    weights = G(I(), "/weightMatrix", C(None))
    options = dict(op="linear.rowProjection", rows=I("/matrix"), right=I("/rightHand"),
                   rankTolerance=1e-10, residualTolerance=1e-12, adaptiveSchur=adaptive_schur)
    solve = T(Q("eq", weights, C(None)), options, {**options, "weightMatrix": weights})
    from ..knowledge_providers import L, V
    projected = V("projected")
    program = Program(L([("projected", solve)], R(
        state=G(projected, "/state"), branch=G(projected, "/branch", C(None)),
        solution=G(projected, "/solution", C(None)), multipliers=G(projected, "/multipliers", C(None)),
        rank=G(projected, "/rank", C(None)), redundant=G(projected, "/redundant", C(None)),
        maximumResidual=G(projected, "/maximumResidual", C(None)),
        conditionWitness=G(projected, "/conditionWitness", C(None)),
        conflictWitness=G(projected, "/witness", C(None)))))
    inputs = ["matrix", "rightHand", "weightMatrix"]
    outputs = ["state", "branch", "solution", "multipliers", "rank", "redundant",
               "maximumResidual", "conditionWitness", "conflictWitness"]
    contract = ordinary_contract("creator", "contact-project-affine-rows", inputs, outputs, nullable=["weightMatrix"])
    return program, contract


def install_candidate(assembly, *, adaptive_schur):
    """Install in an explicitly authorized E09 candidate assembly, not in the live file."""
    if getattr(getattr(assembly, "item", None), "derivative", None) != "E09":
        raise OwnedFault("incomplete_worked_fixture", "Only the actual owning E09 candidate may author this operator")
    program, contract = candidate_definition(adaptive_schur=adaptive_schur)
    return assembly.program(OPERATION, program, contract)


def rank_boundary_scope(branch):
    """Bind the existing independent verifier to actual producer output."""
    if branch not in {"guarded-schur-cholesky", "rank-aware-row-basis"}:
        raise OwnedFault("incomplete_worked_fixture", "D18 guard needs an exact observed native branch")
    return {"matrix": "/matrix", "rightHand": "/rightHand", "solution": "/invocation/result/solution",
            "outcome": "/invocation/result/state", "branch": "/invocation/result/branch",
            "acceptedOutcome": "solved", "rejectedOutcome": "unresolved-inconsistent-at-guarded-rank",
            "requiredBranch": branch, "relativeDeterminantBoundary": 1e-10, "maximumPositionError": 1e-4}
