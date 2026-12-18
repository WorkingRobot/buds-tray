#!/usr/bin/env python3
"""Regenerate src/models.in from a Nothing X APK: tools/gen-models.py base.apk > src/models.in"""

import json
import sys
import zipfile
from collections import defaultdict

CONFIG = "assets/flutter_assets/assets/config/"
NOISE_CONTROL = [10, 20, 21, 22]
EQ_PRESETS = {
    "B184": [(1, "Rock"), (2, "Electronic"), (3, "Pop"), (4, "Vocals"), (5, "Classical"), (6, "Custom")],
}

apk = zipfile.ZipFile(sys.argv[1])


def load(name):
    return json.loads(apk.read(CONFIG + name))


names = {}
for sku in load("devices_info_list.json")["deviceSkuResps"]:
    spu = sku["deviceSpu"]
    if spu.get("modelId") and spu.get("bluetoothName"):
        names[spu["modelId"]] = spu["bluetoothName"]

print("&[")
for entry in load("ear_white_list.json"):
    code = entry["id"]
    if code not in names:
        continue
    config = entry["configs"][-1]
    gestures = defaultdict(list)
    for group in (config.get("controls") or {}).get("earGestureGroups", []):
        for gesture in group["gestures"]:
            if gesture["deviceType"] not in (2, 3) or gesture["gesture"] <= 0:
                continue
            ops = gestures[gesture["gesture"]]
            for option in (o for g in gesture["operationGroups"] for o in g["operations"]):
                expanded = NOISE_CONTROL if option["operation"] == 10 else [option["operation"]]
                ops += [op for op in expanded if op > 0 and op not in ops]
    presets = ", ".join(f'({v}, "{n}")' for v, n in EQ_PRESETS.get(code, []))
    gesture_ops = ", ".join(f"({g}, &{ops})" for g, ops in sorted(gestures.items()))
    print(f"    Model {{")
    print(f'        name: "{names[code]}",')
    print(f"        anc_modes: 0b{config.get('ancLevel') or 0:06b},")
    print(f"        eq_presets: &[{presets}],")
    print(f"        gestures: &[{gesture_ops}],")
    print(f"    }},")
print("]")
