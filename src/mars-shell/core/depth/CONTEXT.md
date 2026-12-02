# mars-depth

Works out one picture's depth map in a child process, as `mars-recolour` recolours: the
runtime and the model's 300 MB are back with the system the moment it exits. Words as in
`../../GLOSSARY.md` (Wallpaper); the model and runtime choices are ADRs 0006 and 0007.

## The model

Depth Anything V2 Small, fp32, the ONNX export from Hugging Face
`onnx-community/depth-anything-v2-small` (`onnx/model.onnx`). Its input is `pixel_values`
(1×3×H×W, ImageNet mean and deviation), its output `predicted_depth` (1×H×W), relative inverse
depth: near is high. Both sides must be multiples of 14, the model's patch.

- The short side is 322 and the long side follows the picture up to 1036, so the map covers the
  whole picture and a wide picture's per-screen crop keeps its detail. Past 1036 (wider than
  3.2:1) the input is squeezed rather than cropped: the map still covers every pixel, and the GPU
  stretches it anyway.
- A picture with alpha is laid over black first, as the trial did.
- At most 4 threads, as the trial measured it (0.16–0.26 s for a 518×322 map).

## The numbers come from the trial

The normalising (1st to 99th percentile), the flat check (a quadratic surface fitted to the map:
`r2 > 0.9` and the top tenth nearer than the middle third by more than 0.05) and the smoothing
(3×3 dilation, then a gaussian of σ 0.8 px truncated at 4σ, edges mirrored) are the trial's
numpy and scipy steps, ported one for one, so its 400 verdicts carry over. The flat check runs on
the normalised map before smoothing; the stored map is the smoothed one.

## What it writes

- `MAP.png`: the smoothed map, 8-bit grey, at the model's own size.
- `FACTS.json`: `model` (the stem of `--model`'s file name, so core can tell another model's
  facts), the map's `width` and `height`, `r2`, `top`, `spread` (the raw output's 1st-to-99th
  percentile range, kept so a noise rule can be added from real cases), `verdict` (`ready` or
  `flat`), `seconds` for the whole run and `peak_resident_mib`, for core to log.

## The runtime

`ort` opens `libonnxruntime.so` from the library path when the run starts (core's
`CONTEXT.md`). Setting `LD_LIBRARY_PATH` points one run at another build of the runtime.

## The trial's verdicts as fixed data

`tests/trial_verdicts.json` holds what `mars-depth` gave the 419 trial wallpapers on Arch's
onnxruntime 1.29: each picture's source, its sha256, the verdict, `r2` and `top`. It holds no
pictures: they belong to their authors. The test that checks them needs the model, the runtime
and the pictures, so it is ignored by default:

```sh
jq -r '.[] | "\(.url)\t\(.file)"' depth/tests/trial_verdicts.json |
  while IFS=$'\t' read -r url file; do curl -sfL -o "$PICTURES/$file" "$url"; done
MARS_DEPTH_TRIAL_PICTURES=$PICTURES MARS_DEPTH_MODEL=$MODEL \
  cargo test --release -p mars-depth -- --ignored
```

Run it after any change to the model, the runtime or the steps above. The urls follow each
repository's `HEAD`, so a picture changed upstream is reported by its sha256, apart from the
verdicts that changed.
