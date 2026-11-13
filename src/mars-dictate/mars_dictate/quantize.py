"""8-bit weights for the speech encoder: half the memory of fp16, the same transcripts
(checked on the bench recordings). install.sh runs it once, after the download.

Each weight of a MatMul or (Group)Convolution becomes uint8 with a scale and a zero point
per output channel, and the model turns it back into floats on the fly: the
Convert → Subtract → Multiply pattern OpenVINO's GPU plugin runs as a compressed weight
(the one NNCF's weight compression makes; done here with OpenVINO alone, as NNCF would pull
in ~300 MB of scipy and scikit-learn for this one step).
"""
import sys

import numpy as np
import openvino as ov
import openvino.opset13 as ops

MIN_SIZE = 4096  # smaller weights (norms, biases) stay as they are


def _weight(op):
    """(the float weight Constant, the Convert after it or None) feeding op's weight
    input, or None."""
    src = op.input(1).get_source_output().get_node()
    convert = None
    if src.get_type_name() == "Convert":
        convert, src = src, src.input(0).get_source_output().get_node()
    if src.get_type_name() != "Constant" or src.get_output_element_type(0) not in (ov.Type.f16, ov.Type.f32):
        return None
    return src, convert


def _channel_axis(op, shape):
    """The axis that holds the output channels: one scale each."""
    if op.get_type_name() == "MatMul":
        return len(shape) - 2 if op.get_attributes().get("transpose_b") else len(shape) - 1
    return 0  # Convolution [out, in, ...], GroupConvolution [groups, out, in, ...] (per group)


def compress(model):
    done = 0
    for op in model.get_ordered_ops():
        if op.get_type_name() not in ("MatMul", "Convolution", "GroupConvolution"):
            continue
        found = _weight(op)
        if not found:
            continue
        const, convert = found
        w = const.get_data().astype(np.float32)
        if w.size < MIN_SIZE or w.ndim < 2:
            continue
        axis = _channel_axis(op, w.shape)
        if op.get_type_name() == "GroupConvolution":
            reduce = tuple(range(2, w.ndim))  # per group and output channel
        else:
            reduce = tuple(i for i in range(w.ndim) if i != axis)
        lo, hi = w.min(axis=reduce, keepdims=True), w.max(axis=reduce, keepdims=True)
        lo, hi = np.minimum(lo, 0), np.maximum(hi, 0)  # zero stays exact
        scale = (hi - lo) / 255
        scale[scale == 0] = 1
        zero = np.clip(np.round(-lo / scale), 0, 255)
        q = np.clip(np.round(w / scale + zero), 0, 255).astype(np.uint8)
        node = ops.convert(ops.constant(q), ov.Type.f16)
        node = ops.subtract(node, ops.convert(ops.constant(zero.astype(np.uint8)), ov.Type.f16))
        node = ops.multiply(node, ops.constant(scale.astype(np.float16)))
        out_type = op.input(1).get_element_type()
        if out_type != ov.Type.f16:
            node = ops.convert(node, out_type)
        op.input(1).replace_source_output(node.output(0))
        done += 1
    return done


if __name__ == "__main__":
    src, dst = sys.argv[1:3]
    if src.endswith(".onnx"):
        # saved as OpenVINO's own format first and read back: saving folds the weights'
        # Transposes and Reshapes into the Constants, so all of them get compressed (as
        # from an fp16 install's encoder), not 267 of 291
        tmp = dst.removesuffix(".xml") + "-fp16.xml"
        ov.save_model(ov.convert_model(src), tmp, compress_to_fp16=True)
        model = ov.Core().read_model(tmp)
    else:
        tmp = None
        model = ov.Core().read_model(src)
    n = compress(model)
    ov.save_model(model, dst, compress_to_fp16=True)  # what stays float (norms, biases): fp16
    if tmp:
        import os
        del model
        for f in (tmp, tmp.removesuffix(".xml") + ".bin"):
            os.remove(f)
    print(f"{n} weights to 8 bits")
