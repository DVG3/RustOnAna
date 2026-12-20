"""Z-Anatomy -> raw pack exporter (runs inside Blender headless).

Usage:
    blender -b Startup.blend --python tools/zanatomy_export/export.py -- --out assets/raw/za

Reads the Blender scene only (never saves the .blend) and writes:
    structures.json   one record per renderable structure (mesh / bevelled curve)
    geometry.bin      packed vertex/index buffers referenced by structures.json
    materials.json    PBR approximation of every material
    tree.json         collection hierarchy + flags (region / reference branches)
    notes.json        wikipedia notes keyed by text-block name
    translations.json original Translations text block (EN/LAT/FR/ES/PT)
    report.json       statistics and warnings for review

Units: metres, Blender Z-up, world-space (all transforms baked).
"""

import bpy
import json
import os
import re
import struct
import sys
import time
from collections import Counter

import numpy as np

EXCLUDED_TEXTS = {"Translations", "Dictionary", "Wiki Phrases", "Wiki Results"}
NORMAL_QUANT = 1000.0


def parse_args():
    argv = sys.argv
    if "--" not in argv:
        return {"out": "assets/raw/za"}
    args = argv[argv.index("--") + 1:]
    out = "assets/raw/za"
    i = 0
    while i < len(args):
        if args[i] == "--out" and i + 1 < len(args):
            out = args[i + 1]
            i += 2
        else:
            i += 1
    return {"out": out}


# ---------------------------------------------------------------------------
# materials
# ---------------------------------------------------------------------------

def find_principled(tree, depth=0, seen=None):
    if tree is None or depth > 4:
        return None
    if seen is None:
        seen = set()
    if tree.name in seen:
        return None
    seen.add(tree.name)
    for node in tree.nodes:
        if node.type == "BSDF_PRINCIPLED":
            return node
    for node in tree.nodes:
        if node.type == "GROUP" and node.node_tree is not None:
            hit = find_principled(node.node_tree, depth + 1, seen)
            if hit is not None:
                return hit
    return None


def export_materials():
    out = {}
    unresolved = []
    for mat in bpy.data.materials:
        rec = {
            "name": mat.name,
            "base_color": [0.62, 0.62, 0.62],
            "roughness": 0.55,
            "metallic": 0.0,
            "alpha": 1.0,
            "alpha_mode": "OPAQUE",
            "resolved": False,
            "source": "default",
        }
        node = find_principled(mat.node_tree) if mat.use_nodes else None
        if node is not None:
            base = node.inputs["Base Color"].default_value
            rec["base_color"] = [round(float(base[0]), 4), round(float(base[1]), 4), round(float(base[2]), 4)]
            rec["roughness"] = round(float(node.inputs["Roughness"].default_value), 4)
            rec["metallic"] = round(float(node.inputs["Metallic"].default_value), 4)
            try:
                rec["alpha"] = round(float(node.inputs["Alpha"].default_value), 4)
            except Exception:
                pass
            rec["resolved"] = True
            rec["source"] = "principled"
        else:
            unresolved.append(mat.name)
        blend = str(getattr(mat, "blend_method", "OPAQUE") or "OPAQUE")
        if blend in ("BLEND", "HASHED", "CLIP"):
            rec["alpha_mode"] = "BLEND" if blend in ("BLEND", "HASHED") else "MASK"
        out[mat.name] = rec
    return out, unresolved


# ---------------------------------------------------------------------------
# geometry helpers
# ---------------------------------------------------------------------------

def clean_space(name):
    return " ".join(name.split())


def classify_names(ob):
    """Return (data_name, base_name, variant_marker, side, canonical_en)."""
    data_name = clean_space(ob.data.name if ob.data else "").strip("'")
    obj_name = clean_space(ob.name).strip("'")
    if not data_name:
        data_name = obj_name
    side = None
    if obj_name != data_name:
        if obj_name in (data_name + "l", data_name + ".l"):
            side = "l"
        elif obj_name in (data_name + "r", data_name + ".r"):
            side = "r"
    if side is None and obj_name.endswith((".l", ".r")) and data_name == obj_name[:-2]:
        side = obj_name[-1]
    base = data_name
    marker = None
    m = re.search(r"\.([oe]\d*)$", base)
    if m:
        marker = m.group(1)
        base = base[: -(len(marker) + 1)]
    canonical = base
    if marker:
        canonical += "." + marker
    if side:
        canonical += "." + side
    return data_name, base.strip(), marker, side, canonical.strip()


def display_name(base, marker):
    if not marker:
        return base
    if marker.startswith("o"):
        return f"{base} (origin)"
    num = marker[1:]
    if num:
        return f"{base} (insertion {num})"
    return f"{base} (insertion)"


def extract_geometry(ob, depsgraph):
    """Evaluate object into arrays. Returns dict or None when no triangles."""
    eo = ob.evaluated_get(depsgraph)
    me = eo.to_mesh()
    if me is None:
        return None
    try:
        nt = len(me.loop_triangles)
        if nt == 0:
            me.calc_loop_triangles()
            nt = len(me.loop_triangles)
        if nt == 0:
            return None
        nv = len(me.vertices)
        nl = len(me.loops)
        if nv == 0 or nl == 0:
            return None

        tri_loops = np.empty(nt * 3, dtype=np.int32)
        me.loop_triangles.foreach_get("loops", tri_loops)
        tri_mat = np.empty(nt, dtype=np.int32)
        me.loop_triangles.foreach_get("material_index", tri_mat)

        co = np.empty(nv * 3, dtype=np.float32)
        me.vertices.foreach_get("co", co)
        co = co.reshape(nv, 3).astype(np.float64)

        loop_verts = np.empty(nl, dtype=np.int32)
        me.loops.foreach_get("vertex_index", loop_verts)

        normals = np.empty(nl * 3, dtype=np.float32)
        got_normals = False
        try:
            cn = me.corner_normals
            if len(cn) == nl:
                cn.foreach_get("vector", normals)
                got_normals = True
        except Exception:
            got_normals = False
        if not got_normals:
            vn = np.empty(nv * 3, dtype=np.float32)
            me.vertices.foreach_get("normal", vn)
            normals = vn.reshape(nv, 3)[loop_verts].astype(np.float32)
        normals = normals.reshape(nl, 3).astype(np.float64)

        # materials on the evaluated mesh
        slots = []
        slot_lookup = {}
        for m in me.materials:
            nm = m.name if m is not None else "Default"
            if nm not in slot_lookup:
                slot_lookup[nm] = len(slots)
                slots.append(nm)
        if not slots:
            slots = ["Default"]
            slot_lookup["Default"] = 0

        M = np.array(eo.matrix_world, dtype=np.float64)
        lin = M[:3, :3]
        det = float(np.linalg.det(lin))
        co_w = co @ lin.T + M[:3, 3]
        nmat = np.linalg.inv(lin).T
        n_w = normals @ nmat.T
        lengths = np.linalg.norm(n_w, axis=1, keepdims=True)
        n_w = n_w / np.maximum(lengths, 1e-12)
    finally:
        eo.to_mesh_clear()

    # per-corner dedup on (vertex, quantized normal)
    corner_verts = loop_verts[tri_loops]
    corner_normals = n_w[tri_loops]
    q = np.rint(corner_normals * NORMAL_QUANT).astype(np.int32)
    key = np.empty((len(corner_verts), 4), dtype=np.int32)
    key[:, 0] = corner_verts
    key[:, 1:] = q
    uniq, inv = np.unique(key, axis=0, return_inverse=True)
    inv = inv.reshape(-1).astype(np.uint32)

    verts = np.empty((len(uniq), 3), dtype=np.float32)
    verts[:] = co_w[uniq[:, 0]].astype(np.float32)
    nr = uniq[:, 1:].astype(np.float64)
    nr = nr / np.maximum(np.linalg.norm(nr, axis=1, keepdims=True), 1e-12)
    vnorm = nr.astype(np.float32)

    tris = inv.reshape(nt, 3)
    if det < 0.0:
        tris = tris[:, [0, 2, 1]]

    mat_slot = np.clip(tri_mat, 0, len(slots) - 1).astype(np.int32)

    used_slots = [int(x) for x in np.unique(mat_slot)]
    materials = [slots[s] for s in used_slots]
    remap = {s: i for i, s in enumerate(used_slots)}

    sub_indices = []
    submeshes = []
    cursor = 0
    for s in used_slots:
        sel = mat_slot == s
        flat = tris[sel].reshape(-1).astype(np.uint32)
        sub_indices.append(flat)
        submeshes.append({"material_slot": remap[s], "index_start": cursor, "index_count": int(flat.size)})
        cursor += int(flat.size)

    indices = np.concatenate(sub_indices) if sub_indices else np.zeros(0, dtype=np.uint32)
    interleaved = np.empty((len(verts), 6), dtype=np.float32)
    interleaved[:, :3] = verts
    interleaved[:, 3:] = vnorm
    return {
        "vertex_count": int(len(verts)),
        "index_count": int(len(indices)),
        "triangle_count": int(nt),
        "vertices": interleaved,
        "indices": indices,
        "submeshes": submeshes,
        "materials": materials,
        "bbox_min": [round(float(v), 4) for v in verts.min(axis=0)] if len(verts) else [0, 0, 0],
        "bbox_max": [round(float(v), 4) for v in verts.max(axis=0)] if len(verts) else [0, 0, 0],
    }


# ---------------------------------------------------------------------------
# tree / notes / translations
# ---------------------------------------------------------------------------

def export_tree(scene):
    bonus = bpy.data.collections.get("Bonus collection")
    region_root = None
    reference_root = None
    if bonus:
        for c in bonus.children:
            nm = clean_space(c.name).rstrip("'")
            if nm == "Regions of human body":
                region_root = c
            elif nm.startswith("Reference lines"):
                reference_root = c

    region_names = set()
    def collect_region(c):
        region_names.add(c.name)
        for ch in c.children:
            collect_region(ch)
    if region_root:
        collect_region(region_root)

    reference_names = set()
    def collect_ref(c):
        reference_names.add(c.name)
        for ch in c.children:
            collect_ref(ch)
    if reference_root:
        collect_ref(reference_root)

    bonus_names = set()
    def collect_bonus(c):
        bonus_names.add(c.name)
        for ch in c.children:
            collect_bonus(ch)
    if bonus:
        collect_bonus(bonus)

    nodes = []
    for c in bpy.data.collections:
        parents = [p.name for p in bpy.data.collections if c.name in [ch.name for ch in p.children]]
        # faster parent lookup below
        nodes.append(c)
    parent_of = {}
    for c in bpy.data.collections:
        for ch in c.children:
            parent_of[ch.name] = c.name
    out = []
    for c in bpy.data.collections:
        eng = c.get("English")
        out.append({
            "name": c.name,
            "english": str(eng).rstrip("'") if eng else None,
            "parent": parent_of.get(c.name),
            "direct_objects": len(c.objects),
            "in_bonus_tree": c.name in bonus_names,
            "in_region_branch": c.name in region_names,
            "in_reference_branch": c.name in reference_names,
        })
    systems = []
    for c in scene.collection.children:
        m = re.match(r"^(\d+):\s*(.+)$", clean_space(c.name))
        if m:
            systems.append({"number": int(m.group(1)), "name": m.group(2).strip(), "collection": c.name})
    return {
        "nodes": out,
        "systems": systems,
        "bonus_collection": "Bonus collection" if bonus else None,
        "region_root": region_root.name if region_root else None,
        "reference_root": reference_root.name if reference_root else None,
        "top_level": [c.name for c in scene.collection.children],
    }


def export_notes():
    notes = []
    for t in bpy.data.texts:
        nm = t.name
        if nm in EXCLUDED_TEXTS:
            continue
        if re.match(r"^\d+\.", nm):
            continue
        text = t.as_string()
        if not text.strip():
            continue
        notes.append({"name": nm, "text": text})
    return notes


def export_translations():
    tr = bpy.data.texts.get("Translations")
    if tr is None:
        return {"languages": [], "rows": []}
    lines = tr.as_string().splitlines()
    if not lines:
        return {"languages": [], "rows": []}
    langs = lines[0].split(";")
    rows = []
    for ln in lines[1:]:
        if not ln.strip():
            continue
        rows.append(ln.split(";"))
    return {"languages": langs, "rows": rows}


# ---------------------------------------------------------------------------
# main
# ---------------------------------------------------------------------------

def main():
    opts = parse_args()
    out_dir = os.path.abspath(opts["out"])
    os.makedirs(out_dir, exist_ok=True)
    t0 = time.time()
    scene = bpy.context.scene
    depsgraph = bpy.context.evaluated_depsgraph_get()

    print("[export] materials...")
    materials, unresolved = export_materials()

    renderables = []
    skipped = Counter()
    for ob in bpy.data.objects:
        if ob.type == "MESH":
            nm = ob.name
            if nm.endswith((".j", ".i", ".g")) or nm == "HOW TO ...":
                skipped["label_mesh"] += 1
                continue
            if ob.data is None or len(ob.data.polygons) == 0:
                skipped["empty_mesh"] += 1
                continue
            renderables.append(ob)
        elif ob.type == "CURVE":
            if ob.data is not None and ob.data.bevel_depth > 0:
                renderables.append(ob)
            else:
                skipped["flat_curve"] += 1
        else:
            skipped[ob.type.lower()] += 1

    print(f"[export] {len(renderables)} renderable structures, skipped={dict(skipped)}")

    # Cap curve tessellation: Z-Anatomy uses very high resolution/bevel on
    # thin vessels and nerves (one retinal artery is >200k triangles).
    # 6 subdivisions per segment and 12 bevel sides are visually lossless
    # at anatomical viewing distances and cut curve triangles ~4x.
    capped_curves = 0
    for ob in renderables:
        if ob.type == "CURVE" and ob.data is not None:
            cd = ob.data
            changed = False
            if cd.resolution_u > 6:
                cd.resolution_u = 6
                changed = True
            if cd.bevel_resolution > 2:
                cd.bevel_resolution = 2
                changed = True
            if changed:
                capped_curves += 1
    if capped_curves:
        bpy.context.view_layer.update()
        depsgraph = bpy.context.evaluated_depsgraph_get()
    print(f"[export] capped {capped_curves} curve datablocks")

    bin_path = os.path.join(out_dir, "geometry.bin")
    structures = []
    errors = []
    total_verts = 0
    total_indices = 0
    total_tris = 0
    offset = 0

    with open(bin_path, "wb") as bf:
        for idx, ob in enumerate(renderables):
            try:
                geo = extract_geometry(ob, depsgraph)
            except Exception as exc:  # noqa: BLE001
                errors.append({"object": ob.name, "error": repr(exc)})
                geo = None
            if geo is None:
                skipped["no_triangles"] += 1
                continue

            data_name, base, variant, side, canonical = classify_names(ob)
            n_sub = len(geo["submeshes"])
            header = struct.pack("<III", geo["vertex_count"], geo["index_count"], n_sub)
            vbytes = geo["vertices"].tobytes()
            ibytes = geo["indices"].tobytes()
            sm = b"".join(struct.pack("<III", s["material_slot"], s["index_start"], s["index_count"]) for s in geo["submeshes"])
            byte_len = len(header) + len(vbytes) + len(ibytes) + len(sm)
            bf.write(header)
            bf.write(vbytes)
            bf.write(ibytes)
            bf.write(sm)

            variant_flag = variant is not None or (base.startswith("(") and base.endswith(")"))
            structures.append({
                "index": len(structures),
                "object_name": ob.name,
                "data_name": data_name,
                "base_name": base,
                "display_en": display_name(base, variant),
                "variant_marker": variant,
                "side": side,
                "canonical_en": canonical,
                "variant": bool(variant_flag),
                "kind": ob.type.lower(),
                "collections": [c.name for c in ob.users_collection],
                "materials": geo["materials"],
                "vertex_count": geo["vertex_count"],
                "index_count": geo["index_count"],
                "triangle_count": geo["triangle_count"],
                "submeshes": geo["submeshes"],
                "bbox_min": geo["bbox_min"],
                "bbox_max": geo["bbox_max"],
                "geom_offset": offset,
                "geom_bytes": byte_len,
                "hidden_default": bool(ob.hide_get()),
            })
            offset += byte_len
            total_verts += geo["vertex_count"]
            total_indices += geo["index_count"]
            total_tris += geo["triangle_count"]
            if (idx + 1) % 250 == 0:
                print(f"[export] {idx + 1}/{len(renderables)} structures, tris={total_tris}, {time.time() - t0:.1f}s")

    print("[export] tree, notes, translations...")
    tree = export_tree(scene)
    notes = export_notes()
    translations = export_translations()

    # global bbox over renderable structures
    gmin = [1e9, 1e9, 1e9]
    gmax = [-1e9, -1e9, -1e9]
    for s in structures:
        for i in range(3):
            gmin[i] = min(gmin[i], s["bbox_min"][i])
            gmax[i] = max(gmax[i], s["bbox_max"][i])

    report = {
        "source_file_version": list(bpy.data.version),
        "blender_version": bpy.app.version_string,
        "renderable_candidates": len(renderables),
        "structures": len(structures),
        "skipped": dict(skipped),
        "errors": errors,
        "total_vertices": total_verts,
        "total_indices": total_indices,
        "total_triangles": total_tris,
        "geometry_bytes": offset,
        "global_bbox_min": [round(v, 4) for v in gmin],
        "global_bbox_max": [round(v, 4) for v in gmax],
        "global_bbox_size": [round(gmax[i] - gmin[i], 4) for i in range(3)],
        "materials_total": len(materials),
        "materials_unresolved": unresolved,
        "notes": len(notes),
        "translations_rows": len(translations["rows"]),
        "elapsed_sec": round(time.time() - t0, 2),
    }

    def dump(name, obj):
        with open(os.path.join(out_dir, name), "w", encoding="utf-8") as f:
            json.dump(obj, f, ensure_ascii=False, separators=(",", ":"))
        print(f"[export] wrote {name} ({os.path.getsize(os.path.join(out_dir, name)) / 1e6:.2f} MB)")

    dump("structures.json", structures)
    dump("materials.json", materials)
    dump("tree.json", tree)
    dump("notes.json", notes)
    dump("translations.json", translations)
    dump("report.json", report)
    print("[export] DONE", json.dumps({k: report[k] for k in ("structures", "total_triangles", "geometry_bytes", "notes", "elapsed_sec")}))


if __name__ == "__main__":
    main()
