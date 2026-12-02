# Wallpaper depth maps come from Depth Anything V2 Small, in fp32

Depth maps are worked out by Depth Anything V2 Small (Apache-2.0), using the fp32 ONNX file
(99 MB) from Hugging Face `onnx-community/depth-anything-v2-small`, pinned by sha256.

The Base, Large and Giant sizes are CC-BY-NC, so they can't ship in Mars. The int8 file is
27 MB, but on 419 trial wallpapers it saved only 0.06 s and 36 MB of peak RAM per picture,
and it flipped the flat check's verdict on 7 of them. The flat check was tuned on fp32, so
moving to int8 means tuning it again on int8 output.
