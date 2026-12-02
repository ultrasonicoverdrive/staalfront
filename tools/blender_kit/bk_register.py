"""The texture register of the Blender kit (WP11.8a): load `textures.json`, check it, and check a
downloaded file against its entry.

Standard library only, so the tests need neither Blender nor numpy. A tool names an input by `id`;
the hash, the licence and the source are read from the register, never copied into a tool.
"""
import hashlib
import json
import os
import re

HERE = os.path.dirname(os.path.abspath(__file__))
REGISTER_PATH = os.path.join(HERE, "textures.json")

REQUIRED = ["id", "kind", "site", "url", "author", "licence", "licence_page", "checked", "sha256", "file", "used_by"]
OPTIONAL = ["page", "note"]
KINDS = ["texture", "asset_pack"]
TOOLS = ["vehicles", "terrain", "makehuman", "buildings"]
TOP = ["_about", "version", "entries"]


class RegisterError(Exception):
    pass


def validate_register(reg):
    """Raise `RegisterError` unless `reg` is a well-formed register: right keys (none unknown, none
    missing), unique ids, a 64-digit lower-case hex SHA-256, a known kind and tool names, and https
    URLs. Returns the list of entries."""
    if not isinstance(reg, dict):
        raise RegisterError("the register must be a JSON object")
    for k in reg:
        if k not in TOP:
            raise RegisterError(f"unknown top-level key {k!r}")
    for k in ("version", "entries"):
        if k not in reg:
            raise RegisterError(f"missing top-level key {k!r}")
    if reg["version"] != 1:
        raise RegisterError(f"unknown register version {reg['version']!r}")
    entries = reg["entries"]
    if not isinstance(entries, list) or not entries:
        raise RegisterError("`entries` must be a non-empty list")
    seen = set()
    for i, e in enumerate(entries):
        if not isinstance(e, dict):
            raise RegisterError(f"entries[{i}] must be an object")
        where = f"entry {e.get('id', i)!r}"
        for k in e:
            if k not in REQUIRED and k not in OPTIONAL:
                raise RegisterError(f"{where}: unknown key {k!r}")
        for k in REQUIRED:
            if k not in e:
                raise RegisterError(f"{where}: missing field {k!r}")
        for k in e:
            if k == "used_by":
                continue
            if not isinstance(e[k], str) or not e[k].strip():
                raise RegisterError(f"{where}: field {k!r} must be a non-empty string")
        if not re.fullmatch(r"[a-z0-9_]+", e["id"]):
            raise RegisterError(f"{where}: id must be lower-case letters, digits and _")
        if e["id"] in seen:
            raise RegisterError(f"duplicate id {e['id']!r}")
        seen.add(e["id"])
        if e["kind"] not in KINDS:
            raise RegisterError(f"{where}: kind {e['kind']!r} is not one of {KINDS}")
        if not re.fullmatch(r"[0-9a-f]{64}", e["sha256"]):
            raise RegisterError(f"{where}: sha256 must be 64 lower-case hex digits")
        for k in ("url", "licence_page", "page"):
            if k in e and not e[k].startswith("https://"):
                raise RegisterError(f"{where}: {k} must start with https://")
        if not re.fullmatch(r"\d\d-\d\d-\d{4}", e["checked"]):
            raise RegisterError(f"{where}: checked must be dd-mm-yyyy")
        ub = e["used_by"]
        if not isinstance(ub, list) or not ub or any(t not in TOOLS for t in ub):
            raise RegisterError(f"{where}: used_by must be a non-empty list of {TOOLS}")
        if os.path.isabs(e["file"]) or ".." in e["file"].split("/") or "\\" in e["file"]:
            raise RegisterError(f"{where}: file must be a relative path with forward slashes")
    return entries


def load_register(path=REGISTER_PATH):
    """The validated register as a dict id -> entry."""
    with open(path, encoding="utf-8") as f:
        reg = json.load(f)
    return {e["id"]: e for e in validate_register(reg)}


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def resolve(register, entry_id, folder, tool=None):
    """The path of the downloaded file of `entry_id` below `folder`, checked against the register's
    SHA-256. Raises `RegisterError` for an unknown id, a tool that is not in the entry's `used_by`,
    a missing file (the message names the URL) or a hash that differs."""
    if entry_id not in register:
        raise RegisterError(f"texture id {entry_id!r} is not in the register ({REGISTER_PATH})")
    e = register[entry_id]
    if tool is not None and tool not in e["used_by"]:
        raise RegisterError(f"{entry_id}: the register lists it for {e['used_by']}, not for {tool!r}")
    path = os.path.join(folder, *e["file"].split("/"))
    if not os.path.isfile(path):
        raise RegisterError(f"missing input {path} ({e['site']}, {e['url']}); see tools/blender_kit/README.md")
    got = sha256_file(path)
    if got != e["sha256"]:
        raise RegisterError(f"{path}: SHA-256 {got} is not the registered {e['sha256']}")
    return path
