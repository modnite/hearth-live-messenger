#!/usr/bin/env python3
"""Packs Google's selfie segmentation model for hearth-call/src/person.rs.

    pip install tflite numpy
    python3 desktop/tools/pack_person_model.py selfie_segmenter_landscape.tflite desktop/hearth-call/res/person.bin

Source: https://storage.googleapis.com/mediapipe-models/image_segmenter/selfie_segmenter_landscape/float16/latest/selfie_segmenter_landscape.tflite
(Apache License 2.0, see desktop/hearth-call/res/README.md). The numbers are kept as they are (half floats);
only the wrapping changes, so the app needs no TensorFlow library to read it.

File: "HPM1", u32 tensor count, u32 op count, the ops, then the half floats.
Op: 14 x u32: kind, stride, a, b, out, out_h, out_w, out_c, kernel_h, kernel_w, in_c, weights, bias, bias_len.
weights/bias are positions in the half-float block.
"""
import struct
import sys

import numpy as np
import tflite

CONV, DEPTHWISE, UPSCALE2, RELU, HARD_SWISH, SIGMOID, MEAN, ADD, MUL, RESIZE = range(10)
NONE = 0xFFFFFFFF
names = {v: k for k, v in vars(tflite.BuiltinOperator).items() if isinstance(v, int)}
model = tflite.Model.GetRootAsModel(open(sys.argv[1], "rb").read(), 0)
g = model.Subgraphs(0)
floats, ops, slots, source = [], [], {}, {}
used = 0


def shape(t):
    return [int(x) for x in g.Tensors(t).ShapeAsNumpy()] if g.Tensors(t).ShapeLength() else []


def slot(t):
    return slots.setdefault(t, len(slots))


def store(t):
    global used
    data = np.frombuffer(model.Buffers(g.Tensors(source.get(t, t)).Buffer()).DataAsNumpy().tobytes(), "<f2")
    at = used
    floats.append(data)
    used += len(data)
    return at, len(data)


slot(g.Inputs(0))
for i in range(g.OperatorsLength()):
    o = g.Operators(i)
    code = model.OperatorCodes(o.OpcodeIndex())
    name = names[max(code.BuiltinCode(), code.DeprecatedBuiltinCode())]
    ins = [int(x) for x in o.InputsAsNumpy()]
    out = int(o.Outputs(0))
    if name == "DEQUANTIZE":
        source[out] = ins[0]
        continue
    _, h, w, c = shape(out)
    stride, kh, kw, ic, wt, bias, blen, b = 1, 1, 1, shape(ins[0])[3], 0, 0, 0, NONE

    def options(kind):
        x = kind()
        table = o.BuiltinOptions()
        x.Init(table.Bytes, table.Pos)
        return x

    if name in ("CONV_2D", "DEPTHWISE_CONV_2D"):
        k = options(tflite.Conv2DOptions if name == "CONV_2D" else tflite.DepthwiseConv2DOptions)
        assert k.StrideW() == k.StrideH() and k.DilationWFactor() == 1 and k.FusedActivationFunction() == 0
        kind, stride = (CONV if name == "CONV_2D" else DEPTHWISE), k.StrideW()
        kh, kw = shape(ins[1])[1:3]
        assert k.Padding() == 0 or kh == kw == 1
        (wt, _), (bias, blen) = store(ins[1]), store(ins[2])
    elif name == "CUSTOM":
        assert code.CustomCode() == b"Convolution2DTransposeBias" and shape(ins[1]) == [1, 2, 2, ic]
        kind, stride, kh, kw = UPSCALE2, 2, 2, 2
        (wt, _), (bias, blen) = store(ins[1]), store(ins[2])
    elif name in ("ADD", "MUL"):
        kind, b = (ADD if name == "ADD" else MUL), slot(ins[1])
    elif name == "RESIZE_BILINEAR":
        assert options(tflite.ResizeBilinearOptions).HalfPixelCenters()
        kind = RESIZE
    else:
        kind = {"RELU": RELU, "HARD_SWISH": HARD_SWISH, "LOGISTIC": SIGMOID, "MEAN": MEAN}[name]
    ops.append(struct.pack("<14I", kind, stride, slot(ins[0]), b, slot(out), h, w, c, kh, kw, ic, wt, bias, blen))

data = b"HPM1" + struct.pack("<II", len(slots), len(ops)) + b"".join(ops) + np.concatenate(floats).astype("<f2").tobytes()
open(sys.argv[2], "wb").write(data)
print(len(data), "bytes,", len(ops), "ops")
