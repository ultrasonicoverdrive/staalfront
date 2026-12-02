"""Design-sheet validator of the Blender kit (WP11.8a).

A design sheet is a JSON file that holds every number that shapes or paints one model; the build
script has none. The shape of a sheet is described by a schema, itself JSON (the vehicle schema is
`tools/vehicles/sheet_schema.json`; the format is in `tools/blender_kit/README.md`). `validate_sheet`
refuses a sheet with a key the schema does not know, a field the schema requires and the sheet lacks,
a value of the wrong type or outside its range, or a texture id that is not in the register.

Standard library only (plus `bk_register`), so the tests need neither Blender nor numpy.

Schema language, one spec per value:

* `"num"`, `"int"`, `"str"`, `"bool"`, `"texture_id"`: shorthand for `{"type": ...}`.
* `{"type": "num" | "int", "min": a, "max": b}`: a number (bool is not a number); `int` wants an integer.
* `{"type": "str"}`; `{"type": "bool"}`; `{"type": "enum", "values": [...]}`.
* `{"type": "texture_id"}`: a string that is an id in the register, when one is given to `validate_sheet`.
* `{"type": "list", "of": spec, "len": n, "min": n}`: a list; `len` is an exact length, `min` a minimum.
* `{"type": "obj", "fields": {name: spec}, "optional": [names], "variants": {...}}`: an object. Every
  field not in `optional` is required; a key not in `fields` is refused. A key starting with `_` is a
  comment: it may be in any object and must be a string. `variants` is
  `{"on": field, "cases": {value: {"required": [names]}}}`: for the value the sheet has in `field`, the
  listed (otherwise optional) fields are required, and a field that is optional and listed in no case
  of this value is refused.
"""
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
if HERE not in sys.path:
    sys.path.insert(0, HERE)

import bk_register  # noqa: E402


class SheetError(Exception):
    pass


def _is_num(v):
    return isinstance(v, (int, float)) and not isinstance(v, bool)


def _norm(spec):
    return {"type": spec} if isinstance(spec, str) else spec


def _check(value, spec, path, register, errors):
    spec = _norm(spec)
    t = spec.get("type")
    if t in ("num", "int"):
        if t == "int" and (not isinstance(value, int) or isinstance(value, bool)):
            errors.append(f"{path}: must be an integer, got {value!r}")
        elif t == "num" and not _is_num(value):
            errors.append(f"{path}: must be a number, got {value!r}")
        else:
            if "min" in spec and value < spec["min"]:
                errors.append(f"{path}: {value} is below the minimum {spec['min']}")
            if "max" in spec and value > spec["max"]:
                errors.append(f"{path}: {value} is above the maximum {spec['max']}")
    elif t == "str":
        if not isinstance(value, str):
            errors.append(f"{path}: must be a string, got {value!r}")
    elif t == "bool":
        if not isinstance(value, bool):
            errors.append(f"{path}: must be true or false, got {value!r}")
    elif t == "enum":
        if value not in spec["values"]:
            errors.append(f"{path}: {value!r} is not one of {spec['values']}")
    elif t == "texture_id":
        if not isinstance(value, str):
            errors.append(f"{path}: must be a string, got {value!r}")
        elif register is not None and value not in register:
            errors.append(f"{path}: texture id {value!r} is not in the register")
    elif t == "list":
        if not isinstance(value, list):
            errors.append(f"{path}: must be a list, got {type(value).__name__}")
            return
        if "len" in spec and len(value) != spec["len"]:
            errors.append(f"{path}: must have {spec['len']} items, has {len(value)}")
        if "min" in spec and len(value) < spec["min"]:
            errors.append(f"{path}: must have at least {spec['min']} items, has {len(value)}")
        for i, item in enumerate(value):
            _check(item, spec["of"], f"{path}[{i}]", register, errors)
    elif t == "obj":
        if not isinstance(value, dict):
            errors.append(f"{path}: must be an object, got {type(value).__name__}")
            return
        fields = spec["fields"]
        optional = set(spec.get("optional", []))
        required = {k for k in fields if k not in optional}
        allowed = set(fields)
        var = spec.get("variants")
        if var:
            on = value.get(var["on"])
            case = var["cases"].get(on)
            if case is None:
                errors.append(f"{path}.{var['on']}: {on!r} is not one of {list(var['cases'])}")
            else:
                required |= set(case["required"])
            # an optional field named by some case but not by this one is refused
            named = {n for c in var["cases"].values() for n in c["required"]}
            allowed -= named - (set(case["required"]) if case else set())
        for k, v in value.items():
            if k.startswith("_"):
                if not isinstance(v, str):
                    errors.append(f"{path}.{k}: a comment key must hold a string")
                continue
            if k not in allowed:
                errors.append(f"{path}: unknown key {k!r}")
        for k in sorted(required):
            if k not in value:
                errors.append(f"{path}: missing field {k!r}")
        for k, v in value.items():
            if k in fields and k in allowed:
                _check(v, fields[k], f"{path}.{k}", register, errors)
    else:
        errors.append(f"{path}: the schema has an unknown type {t!r}")


def validate_sheet(sheet, schema, register=None):
    """Raise `SheetError` listing every problem found, or return None when the sheet fits `schema`.
    `register` is the dict of `bk_register.load_register()`; with it, texture ids are looked up."""
    errors = []
    _check(sheet, schema, "$", register, errors)
    if errors:
        raise SheetError("design sheet refused:\n  " + "\n  ".join(errors))
