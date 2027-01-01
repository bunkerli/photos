#!/usr/bin/env python3

import argparse
import hashlib
import json
import shutil
import urllib.request
from pathlib import Path

import onnx
from onnx import TensorProto, checker, helper
from onnx.utils import extract_model


REVISION = "9463a9c508a344c837ffefe9d724f3827bf2dc79"
ROOT = (
    "https://huggingface.co/onnx-community/"
    "TinyCLIP-ViT-8M-16-Text-3M-YFCC15M-ONNX/resolve/" + REVISION
)
FILES = {
    "model.onnx": (
        f"{ROOT}/onnx/model_quantized.onnx",
        "10921310ddef06557ec1598d1260470a0a4db53f70ffe0deb60b946dcad6d27a",
    ),
    "tokenizer.json": (
        f"{ROOT}/tokenizer.json",
        "6d9109cc838977f3ca94a379eec36aecc7c807e1785cd729660ca2fc0171fb35",
    ),
    "config.json": (
        f"{ROOT}/config.json",
        "0ca46b868f12305e959a1cfa2b8085e7bffd521f68769ec3bf2999986b55bec3",
    ),
    "preprocessor_config.json": (
        f"{ROOT}/preprocessor_config.json",
        "5df7e578c37e907a431daf47fd592fc49fa50d23ed4c41285a0a34a58a9d2e06",
    ),
}
EXPECTED_OUTPUTS = {
    "image.onnx": "bbf8426b0e548881dcfd9257030dd6139fceeeb4808994968b882ecc3ada291f",
    "text.onnx": "3e14f8c7d0dc646c2fa61ce3192a33926b4390604f26187d01d30d78aa0f68df",
}


def digest(path: Path) -> str:
    value = hashlib.sha256()
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            value.update(chunk)
    return value.hexdigest()


def fetch(path: Path, url: str, expected: str) -> None:
    if not path.exists() or digest(path) != expected:
        temporary = path.with_suffix(path.suffix + ".download")
        with urllib.request.urlopen(url) as response, temporary.open("wb") as target:
            shutil.copyfileobj(response, target)
        temporary.replace(path)
    actual = digest(path)
    if actual != expected:
        raise RuntimeError(f"{path.name}: expected {expected}, got {actual}")


def expose_int32_text_inputs(path: Path) -> None:
    model = onnx.load(path)
    casts = []
    for value in model.graph.input:
        if value.name in {"input_ids", "attention_mask"}:
            internal_name = value.name + "_int64"
            for node in model.graph.node:
                for index, name in enumerate(node.input):
                    if name == value.name:
                        node.input[index] = internal_name
            value.type.tensor_type.elem_type = TensorProto.INT32
            casts.append(
                helper.make_node(
                    "Cast",
                    inputs=[value.name],
                    outputs=[internal_name],
                    to=TensorProto.INT64,
                    name=value.name + "_to_int64",
                )
            )
    for node in reversed(casts):
        model.graph.node.insert(0, node)
    checker.check_model(model)
    onnx.save(model, path)


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("output", type=Path)
    parser.add_argument(
        "--runtime-bundle",
        action="store_true",
        help="keep only files needed by the app after preparing the graphs",
    )
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    for name, (url, expected) in FILES.items():
        fetch(args.output / name, url, expected)

    source = args.output / "model.onnx"
    image = args.output / "image.onnx"
    text = args.output / "text.onnx"
    extract_model(source, image, ["pixel_values"], ["image_embeds"])
    extract_model(
        source,
        text,
        ["input_ids", "attention_mask"],
        ["text_embeds"],
    )
    expose_int32_text_inputs(text)
    for name, expected in EXPECTED_OUTPUTS.items():
        actual = digest(args.output / name)
        if actual != expected:
            raise RuntimeError(f"{name}: expected {expected}, got {actual}")

    manifest = {
        "revision": REVISION,
        "files": {
            name: {"sha256": digest(args.output / name)}
            for name in [
                "image.onnx",
                "text.onnx",
                "tokenizer.json",
                "config.json",
                "preprocessor_config.json",
            ]
        },
    }
    (args.output / "prepared.json").write_text(
        json.dumps(manifest, indent=2) + "\n",
        encoding="utf-8",
    )
    if args.runtime_bundle:
        for name in ["model.onnx", "config.json", "preprocessor_config.json"]:
            (args.output / name).unlink()


if __name__ == "__main__":
    main()
