#!/usr/bin/env python3
"""Generate data/effects.json from the MIT-licensed mightier_amp sources.

Every Mighty Plug Pro model (amp, cab, comp, ...) is a Dart class with:
  - a display name            final name = "..."
  - a model index             int get nuxIndex => N;
  - a parameter list          Parameter(name:, value:, formatter:,
                                       devicePresetIndex:, midiCC:)

The payload offsets and CC numbers are symbolic constants in NuxConstants.dart.
This script resolves them and emits a flat, Rust-friendly table.

Usage:
    python tools/gen_effects.py <path-to>/mightier/lib/bluetooth/devices
"""

import json
import os
import re
import sys

KIND_LABELS = {
    "wah": "Wah",
    "cmp": "Compressor",
    "efx": "EFX",
    "amp": "Amp",
    "eq": "EQ",
    "ng": "Noise Gate",
    "mod": "Modulation",
    "dly": "Delay",
    "rvb": "Reverb",
    "cab": "Cabinet",
    "sr": "Send/Return",
}

FILES = [
    ("Amps.dart", None),
    ("Compressor.dart", None),
    ("EFX.dart", None),
    ("EQ.dart", None),
    ("Modulation.dart", None),
    ("Delay.dart", None),
    ("Reverb.dart", None),
    ("Cabinet.dart", None),
    ("EmptyEffects.dart", None),
    ("../NoiseGate.dart", None),
]


def class_body(text: str, name: str) -> str:
    m = re.search(r"class\s+" + name + r"\s*\{", text)
    if not m:
        return ""
    start = m.end() - 1
    depth = 0
    i = start
    while i < len(text):
        if text[i] == "{":
            depth += 1
        elif text[i] == "}":
            depth -= 1
            if depth == 0:
                return text[start + 1 : i]
        i += 1
    return ""


def parse_classes(text: str):
    out = []
    for m in re.finditer(r"(?m)^(?:abstract\s+)?class\s+(\w+)\s+extends\s+(\w+)\s*\{", text):
        start = m.end() - 1
        depth = 0
        i = start
        while i < len(text):
            if text[i] == "{":
                depth += 1
            elif text[i] == "}":
                depth -= 1
                if depth == 0:
                    break
            i += 1
        out.append({"name": m.group(1), "parent": m.group(2), "body": text[start + 1 : i]})
    return out


def balanced(text: str, open_at: int, open_ch: str, close_ch: str) -> str:
    depth = 0
    i = open_at
    while i < len(text):
        if text[i] == open_ch:
            depth += 1
        elif text[i] == close_ch:
            depth -= 1
            if depth == 0:
                return text[open_at + 1 : i]
        i += 1
    return ""


def parse_params(body: str):
    m = re.search(r"List<Parameter> parameters\s*=\s*\[", body)
    if not m:
        return None
    arr = balanced(body, m.end() - 1, "[", "]")
    params = []
    for pm in re.finditer(r"Parameter\s*\(", arr):
        raw = balanced(arr, pm.end() - 1, "(", ")")

        def string(key):
            mm = re.search(key + r"\s*:\s*\"([^\"]*)\"", raw)
            return mm.group(1) if mm else None

        def number(key):
            mm = re.search(key + r"\s*:\s*(-?\d+)", raw)
            return int(mm.group(1)) if mm else None

        def symbol(key, cls):
            mm = re.search(key + r"\s*:\s*" + cls + r"\.(\w+)", raw)
            return mm.group(1) if mm else None

        params.append(
            {
                "name": string("name"),
                "handle": string("handle"),
                "default": number("value"),
                "formatter": symbol("formatter", "ValueFormatters"),
                "offset_sym": symbol("devicePresetIndex", "PresetDataIndexPlugPro"),
                "offset_num": number("devicePresetIndex"),
                "cc_sym": symbol("midiCC", "MidiCCValuesPro"),
                "master": "masterVolume: true" in raw,
            }
        )
    return params


def main():
    if len(sys.argv) != 2:
        print(__doc__)
        return 1
    root = sys.argv[1]
    constants = open(os.path.join(root, "NuxConstants.dart"), encoding="utf-8").read()

    def constants_of(cls):
        body = class_body(constants, cls)
        return {m.group(1): int(m.group(2)) for m in re.finditer(r"static const (\w+) = (\d+);", body)}

    offsets = constants_of("PresetDataIndexPlugPro")
    ccs = constants_of("MidiCCValuesPro")

    classes = {}
    order = []
    for rel, _ in FILES:
        path = os.path.join(root, "effects", "plug_pro", rel)
        if not os.path.exists(path):
            path = os.path.join(root, "effects", rel)
        if not os.path.exists(path):
            print(f"skip missing {path}")
            continue
        for cls in parse_classes(open(path, encoding="utf-8").read()):
            cls["file"] = os.path.basename(rel)
            classes[cls["name"]] = cls
            order.append(cls["name"])

    def walk(name):
        seen = set()
        while name and name in classes and name not in seen:
            seen.add(name)
            yield classes[name]
            name = classes[name]["parent"]

    def kind_of(name):
        for cls in walk(name):
            m = re.search(r"nuxEffectTypeIndex\s*=>\s*PresetDataIndexPlugPro\.Head_i(\w+)", cls["body"])
            if m:
                return m.group(1).lower()
        return None

    def index_of(cls):
        m = re.search(r"int get nuxIndex\s*=>\s*(\d+)", cls["body"])
        if m:
            return int(m.group(1))
        if re.search(r"int get nuxIndex\s*=>\s*cabIndex", cls["body"]):
            m = re.search(r"static int get cabIndex\s*=>\s*(\d+)", cls["body"])
            if m:
                return int(m.group(1))
        return None

    def name_of(cls):
        m = re.search(r'final (?:name|cabName) = "([^"]*)"', cls["body"])
        return m.group(1) if m else None

    def category_of(name):
        for cls in walk(name):
            m = re.search(r'String get category => "([^"]*)"', cls["body"]) or re.search(
                r'final category = "([^"]*)"', cls["body"]
            )
            if m:
                return m.group(1)
        return None

    kinds = {}
    for cls_name in order:
        cls = classes[cls_name]
        kind = kind_of(cls_name)
        model_index = index_of(cls)
        model_name = name_of(cls)
        if kind is None or model_index is None or not model_name:
            continue

        params = None
        for anc in walk(cls_name):
            params = parse_params(anc["body"])
            if params is not None:
                break
        if params is None:
            continue

        resolved = []
        for p in params:
            offset = p["offset_num"]
            if offset is None and p["offset_sym"]:
                offset = offsets.get(p["offset_sym"])
            cc = ccs.get(p["cc_sym"]) if p["cc_sym"] else None
            # CC 0 is "unknown"/reserved, not a usable parameter controller.
            if cc == 0:
                cc = None
            if offset is None:
                continue
            resolved.append(
                {
                    "name": p["name"],
                    "handle": p["handle"],
                    "default": p["default"] if p["default"] is not None else 0,
                    "offset": offset,
                    "cc": cc,
                    "formatter": p["formatter"],
                    "master": p["master"],
                }
            )

        kind_entry = kinds.setdefault(
            kind,
            {
                "id": kind,
                "label": KIND_LABELS.get(kind, kind.upper()),
                "head_offset": offsets.get("Head_i" + kind.upper()),
                "head_cc": ccs.get("Head_i" + kind.upper()),
                "models": [],
            },
        )
        kind_entry["models"].append(
            {
                "index": model_index,
                "name": model_name,
                "category": category_of(cls_name),
                "params": resolved,
            }
        )

    for k in kinds.values():
        k["models"].sort(key=lambda m: m["index"])
        # Stable, de-duplicated model list (some subclasses share an index).
        seen = set()
        unique = []
        for m in k["models"]:
            key = (m["index"], m["name"])
            if key in seen:
                continue
            seen.add(key)
            unique.append(m)
        k["models"] = unique

    out = {
        "source": "mightier_amp (MIT) - lib/bluetooth/devices/effects/plug_pro",
        "kinds": [kinds[k] for k in sorted(kinds, key=lambda x: (kinds[x]["head_offset"] or 99))],
    }

    dest = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "data", "effects.json")
    os.makedirs(os.path.dirname(dest), exist_ok=True)
    with open(dest, "w", encoding="utf-8") as f:
        json.dump(out, f, indent=1)

    print(f"wrote {dest}")
    for k in out["kinds"]:
        params = max((len(m["params"]) for m in k["models"]), default=0)
        print(f"  {k['id']:4} head={k['head_offset']} cc={k['head_cc']} models={len(k['models']):3} max_params={params}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
