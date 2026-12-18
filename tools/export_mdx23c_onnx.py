#!/usr/bin/env python3
"""Export a ZFTurbo MDX23C TFC-TDF checkpoint to UVR Stem's ONNX contract.

Use a checkout of ZFTurbo/Music-Source-Separation-Training at the revision
listed in docs/MDX23C.md. The exported graph contains the network only; the Rust
pipeline owns STFT, subband packing and inverse STFT.
"""
import argparse
import sys
import types
from pathlib import Path

import onnx
import torch
import yaml


class NetworkOnly(torch.nn.Module):
    def __init__(self, network):
        super().__init__()
        self.network = network

    def forward(self, packed_subbands):
        x = packed_subbands
        first = self.network.first_conv(x)
        y = first.transpose(-1, -2)
        encoded = []
        for block in self.network.encoder_blocks:
            y = block.tfc_tdf(y)
            encoded.append(y)
            y = block.downscale(y)
        y = self.network.bottleneck_block(y)
        for block in self.network.decoder_blocks:
            y = block.upscale(y)
            y = torch.cat([y, encoded.pop()], dim=1)
            y = block.tfc_tdf(y)
        y = y.transpose(-1, -2) * first
        y = self.network.final_conv(torch.cat([x, y], dim=1))
        return y.reshape(x.shape[0], 2, 16, 1024, 128)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--upstream-root", type=Path, required=True)
    parser.add_argument("--config", type=Path, required=True)
    parser.add_argument("--checkpoint", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()

    sys.path.insert(0, str(args.upstream_root.resolve()))
    # The upstream model imports only this helper from its broad training utility module.
    # Supply the tiny helper here to avoid pulling in the full training dependency tree.
    upstream_utils = types.ModuleType("utils.model_utils")
    upstream_utils.prefer_target_instrument = lambda config: (
        [config.training.target_instrument]
        if getattr(config.training, "target_instrument", None)
        else list(config.training.instruments)
    )
    sys.modules["utils.model_utils"] = upstream_utils
    from models.mdx23c_tfc_tdf_v3 import TFC_TDF_net

    def to_namespace(value):
        if isinstance(value, dict):
            return types.SimpleNamespace(**{key: to_namespace(item) for key, item in value.items()})
        if isinstance(value, list):
            return [to_namespace(item) for item in value]
        return value

    config = to_namespace(yaml.safe_load(args.config.read_text()))
    expected_audio = {"n_fft": 12288, "hop_length": 2048, "dim_f": 4096, "chunk_size": 260096, "num_channels": 2, "sample_rate": 44100}
    for key, value in expected_audio.items():
        actual = getattr(config.audio, key, None)
        if actual != value:
            raise SystemExit(f"unsupported MDX23C audio metadata {key}={actual!r}; expected {value}")
    if list(config.training.instruments) != ["Vocals", "Instrumental"] or config.model.num_subbands != 4:
        raise SystemExit("only the validated two-target, four-subband MDX23C model is supported")

    model = TFC_TDF_net(config).eval()
    state = torch.load(args.checkpoint, map_location="cpu", weights_only=True)
    model.load_state_dict(state, strict=True)
    exporter = NetworkOnly(model).eval()
    sample = torch.zeros(1, 16, 1024, 128)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    torch.onnx.export(
        exporter, sample, str(args.output), opset_version=17,
        input_names=["input"], output_names=["output"],
        do_constant_folding=True, dynamo=False,
    )
    graph = onnx.load(str(args.output))
    onnx.checker.check_model(graph)
    actual_input = [dim.dim_value for dim in graph.graph.input[0].type.tensor_type.shape.dim]
    actual_output = [dim.dim_value for dim in graph.graph.output[0].type.tensor_type.shape.dim]
    if actual_input != [1, 16, 1024, 128] or actual_output != [1, 2, 16, 1024, 128]:
        raise SystemExit(f"exported graph has wrong metadata: {actual_input} -> {actual_output}")
    print(f"Exported validated MDX23C graph to {args.output}")


if __name__ == "__main__":
    main()
