# Depth maps are worked out by a Rust child process on Arch's onnxruntime

`mars-depth` (crate `core/depth`) is a short-lived child of mars-core, like `mars-recolour`.
It runs the model through the `ort` crate on Arch's `onnxruntime-cpu` package, then exits, so
the model's 0.3 GB peak goes back to the system.

A Python venv, like dictation's, was the alternative. A machine without dictation has no venv,
so depth would bring a new one of about 150–200 MB, plus a 0.5 s import on every run.
