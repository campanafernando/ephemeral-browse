#!/usr/bin/env python3
"""Measure token counts for the ax_corpus fixtures (HTML raw + optional ax_snapshot dump).

Counters: chars/4 heuristic (ceil(chars/4)), tiktoken o200k_base/cl100k_base
(encode_ordinary, no special tokens), HF tokenizers with a public gpt2
tokenizer.json (add_special_tokens=False). Target-model reference: GPT-4o
o200k_base (provisional); the DeepSeek V4.1 Flash 1214 tokenizer is not
public, so no DeepSeek counts are claimed.

Usage:
  python3 measure_tokens.py [--fixtures DIR] [--ax-dump PATH]
                            [--tokenizer-json PATH] [--out PATH]
                            [--update-manifest]

--ax-dump: JSON object {slug: compact_ax_text} as written by the Rust
token_budget test when TOKEN_BUDGET_DUMP is set, or a directory of
<slug>.txt files. Without it, ax columns are null.
"""

import argparse
import hashlib
import importlib.metadata
import json
import math
import statistics
import sys
from pathlib import Path

HF_TOKENIZER_URL = "https://huggingface.co/Xenova/gpt2/resolve/main/tokenizer.json"
HF_TOKENIZER_COMMIT = "bf2c7f02e0b826c60d03af341171bde20893da66"


def chars4(text: str) -> int:
    return (len(text) + 3) // 4


def p95(values):
    if not values:
        return None
    ordered = sorted(values)
    rank = max(1, math.ceil(0.95 * len(ordered)))
    return ordered[rank - 1]


def load_ax_dump(path: Path) -> dict:
    if path.is_dir():
        return {p.stem: p.read_bytes().decode("utf-8") for p in sorted(path.glob("*.txt"))}
    data = json.loads(path.read_text(encoding="utf-8"))
    if isinstance(data, dict) and "pages" in data:
        return {slug: text for slug, text in data["pages"].items()}
    return data


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--fixtures", type=Path, default=Path(__file__).resolve().parent)
    parser.add_argument("--ax-dump", type=Path, default=None)
    parser.add_argument("--tokenizer-json", type=Path, default=None)
    parser.add_argument("--out", type=Path, default=None)
    parser.add_argument("--update-manifest", action="store_true")
    args = parser.parse_args()

    fixtures = args.fixtures
    manifest_path = fixtures / "manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))

    try:
        import tiktoken
    except ImportError:
        print("tiktoken missing: pip install tiktoken tokenizers", file=sys.stderr)
        return 2
    o200k = tiktoken.get_encoding("o200k_base")
    cl100k = tiktoken.get_encoding("cl100k_base")

    hf_tokenizer = None
    hf_info = {"url": HF_TOKENIZER_URL, "commit": HF_TOKENIZER_COMMIT, "status": "not_loaded"}
    tokenizer_path = args.tokenizer_json
    if tokenizer_path is None:
        candidate = Path("/tmp/opencode/p3-corpus-hf/gpt2-tokenizer.json")
        tokenizer_path = candidate if candidate.is_file() else None
    if tokenizer_path is not None and tokenizer_path.is_file():
        try:
            from tokenizers import Tokenizer

            hf_tokenizer = Tokenizer.from_file(str(tokenizer_path))
            raw = tokenizer_path.read_bytes()
            try:
                vocab = hf_tokenizer.get_vocab_size()
            except TypeError:
                vocab = None
            hf_info = {
                "url": HF_TOKENIZER_URL,
                "commit": HF_TOKENIZER_COMMIT,
                "status": "loaded",
                "file_bytes": len(raw),
                "sha256": hashlib.sha256(raw).hexdigest(),
                "vocab_size": vocab,
            }
        except Exception as error:  # honest degradation, never invented numbers
            hf_info = {"url": HF_TOKENIZER_URL, "commit": HF_TOKENIZER_COMMIT, "status": f"failed: {error}"}
            hf_tokenizer = None

    def count(text: str) -> dict:
        out = {
            "chars4": chars4(text),
            "o200k_base": len(o200k.encode_ordinary(text)),
            "cl100k_base": len(cl100k.encode_ordinary(text)),
            "hf_gpt2": len(hf_tokenizer.encode(text, add_special_tokens=False).ids) if hf_tokenizer else None,
        }
        return out

    ax_texts = load_ax_dump(args.ax_dump) if args.ax_dump else {}

    pages = []
    for entry in manifest["pages"]:
        # Raw bytes decoded without newline translation, matching the Rust test (CRLF counts).
        html_text = (fixtures / entry["file"]).read_bytes().decode("utf-8")
        html_counts = count(html_text)
        ax_text = ax_texts.get(entry["slug"])
        ax_counts = count(ax_text) if ax_text is not None else None
        reduction = None
        if ax_counts is not None:
            reduction = {
                key: (1 - ax_counts[key] / html_counts[key]) if html_counts[key] and ax_counts[key] is not None else None
                for key in html_counts
            }
        pages.append(
            {
                "slug": entry["slug"],
                "title": entry["title"],
                "bytes": entry["bytes"],
                "sha256": entry["sha256"],
                "html": html_counts,
                "ax": ax_counts,
                "ax_chars": len(ax_text) if ax_text is not None else None,
                "reduction": reduction,
            }
        )
        if args.update_manifest:
            entry["tokens"] = {"html": html_counts, "ax": ax_counts}

    def summarize(key_path):
        reductions = []
        errors = []
        for page in pages:
            if page["reduction"] is None or page["reduction"].get(key_path) is None:
                continue
            reductions.append(page["reduction"][key_path])
        for page in pages:
            source = page["html"] if key_path == "html" else page["ax"]
            if source is None:
                continue
            real = source["o200k_base"]
            if real:
                errors.append(abs(source["chars4"] - real) / real * 100)
        return {
            "n": len(reductions),
            "median_reduction": statistics.median(reductions) if reductions else None,
            "p95_reduction": p95(reductions),
            "chars4_vs_o200k_abs_err_pct_median": statistics.median(errors) if errors else None,
            "chars4_vs_o200k_abs_err_pct_p95": p95(errors),
        }

    def reduction_summary(counter):
        values = [p["reduction"][counter] for p in pages if p["reduction"] and p["reduction"].get(counter) is not None]
        return {
            "n": len(values),
            "median_reduction": statistics.median(values) if values else None,
            "min_reduction": min(values) if values else None,
            "max_reduction": max(values) if values else None,
            "p95_reduction": p95(values),
        }

    def error_summary(which):
        values = []
        for page in pages:
            source = page[which]
            if source is None:
                continue
            real = source["o200k_base"]
            if real:
                values.append(abs(source["chars4"] - real) / real * 100)
        return {
            "n": len(values),
            "median_abs_err_pct": statistics.median(values) if values else None,
            "p95_abs_err_pct": p95(values),
            "max_abs_err_pct": max(values) if values else None,
        }

    result = {
        "method": {
            "target_model_reference": "GPT-4o o200k_base (provisorio); DeepSeek V4.1 Flash 1214 sem tokenizer publico - nenhum numero DeepSeek alegado",
            "counters": ["chars4=ceil(chars/4)", "tiktoken o200k_base encode_ordinary", "tiktoken cl100k_base encode_ordinary", "HF tokenizers gpt2 tokenizer.json add_special_tokens=False"],
            "reduction": "1 - ax_tokens/html_tokens por contador; mediana = mediana estatistica (media dos 2 centrais se n par); p95 = nearest-rank ceil(0.95*n)",
            "ax_source": "ax_snapshot compact default (maxItems=200, maxTokens=2000, includeBounds=true) via teste Rust token_budget; dump TOKEN_BUDGET_DUMP" if ax_texts else None,
            "versions": {
                "tiktoken": importlib.metadata.version("tiktoken"),
                "tokenizers": importlib.metadata.version("tokenizers") if hf_tokenizer else None,
            },
            "hf_tokenizer": hf_info,
        },
        "pages": pages,
        "summary": {
            "reduction_by_counter": {counter: reduction_summary(counter) for counter in ["chars4", "o200k_base", "cl100k_base", "hf_gpt2"]},
            "chars4_error_vs_o200k": {"html": error_summary("html"), "ax": error_summary("ax")},
        },
    }

    out = args.out or (fixtures / "measurements.json")
    out.write_text(json.dumps(result, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    if args.update_manifest:
        manifest_path.write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

    print(f"pages={len(pages)} ax={len(ax_texts)} hf={hf_info['status']} out={out}")
    for counter, summary in result["summary"]["reduction_by_counter"].items():
        print(counter, summary)
    print("chars4_error_vs_o200k", result["summary"]["chars4_error_vs_o200k"])
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
