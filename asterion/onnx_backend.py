"""Compile one verified linear receiver and its LoRA into a standard ONNX inference graph."""
from .model import infer,tensor
from .store import require

def compile_projection(package,revision,model_id,adapter_id=None):
    import onnx
    from onnx import helper,TensorProto
    from onnx import numpy_helper
    import numpy as np
    model=package.object(model_id,revision)["value"]
    rows,cols=model["shape"]
    require(type(cols) is int and 0<cols<=4_000_000,"E_MODEL","Unsupported projection extent")
    # Validate exactly the same receiver, dimensions, interface and immutable base as native inference.
    infer(package,revision,model_id,{"interface":model["conditioning"],"values":[0]*cols},adapter_id)
    nodes=[]
    initializers=[]
    def weight(name,desc,shape):
        matrix=np.array(tensor(package,revision,desc,shape),dtype="<f4").reshape(shape).T.copy()
        initializers.append(numpy_helper.from_array(matrix,name))
    weight("W",model["weight"],[rows,cols])
    nodes.append(helper.make_node("MatMul",["input","W"],["base" if adapter_id else "output"]))
    if adapter_id:
        a=package.object(adapter_id,revision)["value"]
        rank=a["rank"]
        weight("A",a["A"],[rank,cols]);weight("B",a["B"],[rows,rank])
        initializers.append(numpy_helper.from_array(np.array(a["alpha"]/rank,dtype="<f4"),"scale"))
        nodes.extend([helper.make_node("MatMul",["input","A"],["low"]),helper.make_node("MatMul",["low","B"],["delta"]),
                      helper.make_node("Mul",["delta","scale"],["scaled"]),helper.make_node("Add",["base","scaled"],["output"])])
    port=lambda name,n:helper.make_tensor_value_info(name,TensorProto.FLOAT,[None,n])
    graph=helper.make_graph(nodes,"AsterionProjection",[port("input",cols)],[port("output",rows)],initializers)
    result=helper.make_model(graph,producer_name="asterion",ir_version=9,opset_imports=[helper.make_opsetid("",17)])
    helper.set_model_props(result,{"asterion.revision":revision,"asterion.conditioning":model["conditioning"],"asterion.model":model_id})
    onnx.checker.check_model(result)
    return result.SerializeToString()
