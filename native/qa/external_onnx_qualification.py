"""Exercise native model storage + optional ONNX CPU execution and hostile contracts.

This small graph is an interoperability fixture, not evidence of a pretrained
vision model. The real model qualification has its own separately pinned receipt.
"""
import hashlib
import json
import subprocess
import sys
import tempfile
from pathlib import Path
import numpy as np
import onnx
from onnx import helper, TensorProto
from asterion.native_model import NativeModel
from asterion.external_onnx import ExternalONNX, _no_external_data

runtime=Path(sys.argv[1]).resolve()
with tempfile.TemporaryDirectory() as d:
    directory=Path(d)
    binary=directory/'graph.onnx'
    model=helper.make_model(helper.make_graph([
        helper.make_node('Softmax',['pixels'],['features'],axis=-1)],'Interop',
        [helper.make_tensor_value_info('pixels',TensorProto.FLOAT,['batch',4])],
        [helper.make_tensor_value_info('features',TensorProto.FLOAT,['batch',4])]),
        opset_imports=[helper.make_opsetid('',17)],ir_version=8)
    onnx.save(model,binary)
    raw=binary.read_bytes()
    package=directory/'Interop.astmodel'
    subprocess.check_output([runtime,'new',package,'Interop','model'])
    with NativeModel(runtime,package,edit=True) as rpc:
        state=rpc.ask('author',expected=rpc.initial['revision'],resources=[{'name':'model','path':str(binary)}],objects=[
            {'id':'Weights','type':'core:binary','refs':[],'authority':'fixed','value':{
                'version':1,'resource':'model','byteLength':len(raw),'sha256':hashlib.sha256(raw).hexdigest(),
                'interface':'onnx/model-v1','contract':{'schema':'onnx/1'}}},
            {'id':'Model','type':'model:external','refs':[],'authority':'fixed','value':{
                'version':1,'backend':'onnxruntime/onnx-v1','model':'Interop/Weights',
                'inputs':{'pixels':{'interface':'interop/pixels-v1','dtype':'f32le','shape':['batch',4]}},
                'outputs':{'features':{'interface':'interop/features-v1','dtype':'f32le','shape':['batch',4]}}}}])
    backend=ExternalONNX(runtime,package,'Interop/Model')
    values=np.asarray([[1,2,3,4],[-3,0,1,1]],dtype=np.float32)
    inputs={'pixels':{'interface':'interop/pixels-v1','dtype':'f32le','shape':[2,4],'values':values}}
    out,receipt=backend.run(inputs)
    expected=np.exp(values-values.max(axis=-1,keepdims=True));expected/=expected.sum(axis=-1,keepdims=True)
    assert np.max(np.abs(out['features']-expected))<1e-6
    again,repeat=backend.run(inputs)
    assert receipt['outputs']==repeat['outputs']
    assert np.array_equal(out['features'],again['features'])
    for bad in [dict(inputs['pixels'],interface='wrong'),dict(inputs['pixels'],values=values.astype(np.float64)),
                dict(inputs['pixels'],shape=[1,4])]:
        try:backend.run({'pixels':bad})
        except ValueError:pass
        else:raise AssertionError('invalid conditioning accepted')
    tensor=helper.make_tensor('hidden',TensorProto.FLOAT,[1],[0.])
    tensor.data_location=TensorProto.EXTERNAL
    item=tensor.external_data.add();item.key='location';item.value='../ungranted-secret.bin'
    model.graph.initializer.append(tensor)
    try:_no_external_data(model)
    except ValueError:pass
    else:raise AssertionError('external file reference accepted')
    print(json.dumps({'nativeRevision':state['revision'],'modelSha256':hashlib.sha256(raw).hexdigest(),
        'provider':receipt['provider'],'backendVersion':receipt['backendVersion'],'repeatOutputHashes':receipt['outputs'],
        'invalidConditioningRejected':3,'externalTensorPathRejected':True,'fixtureOnly':True},indent=2))
