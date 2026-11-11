"""Speech to text: Parakeet TDT 0.6B v3.

Three parts: the mel features (nemo128.onnx, onnxruntime, CPU), the encoder (fp16, OpenVINO,
GPU) and the token-by-token decoder (int8, onnxruntime, CPU). 43–93 ms for 4–12 s of speech.
"""
import re
import threading

import numpy as np
import onnxruntime as rt

from .paths import PARAKEET

RATE = 16000
STEP = 200  # feature frames (10 ms each): inputs are padded to 2 s steps
WARM_UPTO = 2400  # 24 s: a live window never gets longer (session.py cuts at 18 s)
FRAME_S = 0.08  # one encoder frame: 8 feature frames
FRAME_SAMPLES = int(FRAME_S * RATE)


class Transcriber:
    def __init__(self, core, device="GPU"):
        # The decoder runs once or twice per word with tiny inputs: two threads beat
        # many (less hand-off), and the int8 one transcribes the same as fp32.
        opts = rt.SessionOptions()
        opts.intra_op_num_threads = opts.inter_op_num_threads = 2
        cpu = ["CPUExecutionProvider"]
        self.features = rt.InferenceSession(str(PARAKEET / "nemo128.onnx"), opts, providers=cpu)
        self.decoder = rt.InferenceSession(str(PARAKEET / "decoder_joint-model.int8.onnx"), opts, providers=cpu)
        self.encoder = core.compile_model(str(PARAKEET / "encoder-fp16.xml"), device)
        self.request = self.encoder.create_infer_request()
        self.lock = threading.Lock()  # the background warm-up and a dictation share the request

        self.vocab = {}
        for line in open(PARAKEET / "vocab.txt", encoding="utf-8"):
            token, i = line.rstrip("\n").rsplit(" ", 1)
            self.vocab[int(i)] = token.replace("▁", " ")
        self.blank = next(i for i, t in self.vocab.items() if t == "<blk>")
        self.size = len(self.vocab)
        shapes = {i.name: i.shape for i in self.decoder.get_inputs()}
        self.state_shape = [(shapes[n][0], 1, shapes[n][2]) for n in ("input_states_1", "input_states_2")]

    def warm(self, upto=WARM_UPTO, start=STEP):
        """The GPU spends ~1 s preparing for each input length it hasn't seen: run every
        2 s step once, so a real recording never waits for that."""
        for frames in range(start, upto + 1, STEP):
            self._encode(np.zeros((1, 128, frames), np.float32), np.array([frames], np.int64))

    def _encode(self, feats, lens):
        frames = feats.shape[2]
        padded = -(-frames // STEP) * STEP  # the length input masks the padding
        feats = np.pad(feats, ((0, 0), (0, 0), (0, padded - frames)))
        with self.lock:
            out = self.request.infer({"audio_signal": feats, "length": lens})
            enc = out[self.encoder.output("outputs")].copy()
            n = int(out[self.encoder.output("encoded_lengths")][0])
        return enc[0, :, :n].T  # (time, 1024)

    def __call__(self, audio):
        """audio: float32 mono at 16 kHz. Returns the text, punctuated."""
        return self.text(self.tokens(audio)[0])

    def tokens(self, audio):
        """(token ids, the encoder frame each was spoken at, frames in all). A frame is
        FRAME_S long: the gaps between words show where the speaker paused."""
        if len(audio) < RATE // 10:
            return [], [], 0
        feats, lens = self.features.run(
            ["features", "features_lens"],
            {"waveforms": audio[None].astype(np.float32), "waveforms_lens": np.array([len(audio)], np.int64)},
        )
        enc = self._encode(feats, lens)
        ids, frames = self._decode(enc)
        return ids, frames, len(enc)

    def text(self, ids):
        text = "".join(self.vocab[i] for i in ids if not self.vocab[i].startswith("<|"))
        return re.sub(r"\A\s|\s\B|(\s)\b", lambda m: " " if m.group(1) else "", text).strip()

    def _decode(self, enc):
        # Greedy TDT: at each frame the joint network gives a token (or blank) and how
        # many frames to skip next. Up to 10 tokens per frame.
        state = [np.zeros(s, np.float32) for s in self.state_shape]
        tokens, frames, t, emitted = [], [], 0, 0
        length = np.array([1], np.int32)
        while t < len(enc):
            out, s1, s2 = self.decoder.run(
                ["outputs", "output_states_1", "output_states_2"],
                {
                    "encoder_outputs": enc[t][None, :, None],
                    "targets": np.array([[tokens[-1] if tokens else self.blank]], np.int32),
                    "target_length": length,
                    "input_states_1": state[0],
                    "input_states_2": state[1],
                },
            )
            out = out.reshape(-1)
            token, step = int(out[: self.size].argmax()), int(out[self.size :].argmax())
            if token != self.blank:
                state = [s1, s2]
                tokens.append(token)
                frames.append(t)
                emitted += 1
            if step > 0:
                t += step
                emitted = 0
            elif token == self.blank or emitted == 10:
                t += 1
                emitted = 0
        return tokens, frames
