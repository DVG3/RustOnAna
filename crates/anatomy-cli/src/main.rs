//! `anatomy-cli` — offline tooling for anatomy packs.
//!
//! Commands:
//!   anatomy-cli pack build [--raw DIR] [--out DIR] [--error 0.006] [--ratio 0.45]
//!   anatomy-cli i18n export-names [--pack DIR]
//!   anatomy-cli i18n import-names --file FILE [--pack DIR]
//!   anatomy-cli i18n export-notes --system N --out FILE [--pack DIR]
//!   anatomy-cli detail-levels [--pack DIR] [--overrides FILE] [--report FILE]
//!   anatomy-cli info [--pack DIR]

mod detail;
mod glb;
mod pack;
mod reorg;

use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("pack") => match args.get(1).map(String::as_str) {
            Some("build") => cmd_pack_build(&args[2..]),
            Some("reorganize") => cmd_pack_reorganize(&args[2..]),
            _ => bail!("usage: anatomy-cli pack <build|reorganize> [options]"),
        },
        Some("i18n") => match args.get(1).map(String::as_str) {
            Some("export-names") => cmd_export_names(&args[2..]),
            Some("import-names") => cmd_import_names(&args[2..]),
            Some("export-notes") => cmd_export_notes(&args[2..]),
            _ => bail!(
                "usage: anatomy-cli i18n <export-names|import-names|export-notes> [options]"
            ),
        },
        Some("detail-levels") => cmd_detail_levels(&args[1..]),
        Some("info") => cmd_info(&args[1..]),
        _ => {
            eprintln!(
                "anatomy-cli\n\ncommands:\n  pack build [--raw DIR] [--out DIR] [--error F] [--ratio F]\n  i18n export-names [--pack DIR]\n  i18n import-names --file FILE [--pack DIR]\n  i18n export-notes --system N --out FILE [--pack DIR]\n  detail-levels [--pack DIR] [--overrides FILE] [--report FILE]\n  info [--pack DIR]"
            );
            Ok(())
        }
    }
}

fn pack_dir(args: &[String]) -> PathBuf {
    arg(args, "--pack")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("assets/packs/za-anatomy"))
}

fn cmd_pack_build(args: &[String]) -> Result<()> {
    let mut opts = pack::BuildOpts::default();
    if let Some(v) = arg(args, "--raw") {
        opts.raw = PathBuf::from(v);
    }
    if let Some(v) = arg(args, "--out") {
        opts.out = PathBuf::from(v);
    }
    if let Some(v) = arg(args, "--error") {
        opts.error = v.parse().context("--error")?;
    }
    if let Some(v) = arg(args, "--ratio") {
        opts.ratio = v.parse().context("--ratio")?;
    }
    if let Some(v) = arg(args, "--min-tris") {
        opts.min_tris = v.parse().context("--min-tris")?;
    }
    opts.overrides = arg(args, "--overrides").map(PathBuf::from);
    pack::build(&opts)
}

fn cmd_pack_reorganize(args: &[String]) -> Result<()> {
    let dir = pack_dir(args);
    reorg::reorganize_pack(&dir)
}

fn cmd_detail_levels(args: &[String]) -> Result<()> {
    let dir = pack_dir(args);
    let anat_path = dir.join("anatomy.json");
    let text = std::fs::read_to_string(&anat_path)
        .with_context(|| format!("reading {}", anat_path.display()))?;
    let mut anatomy: anatomy_core::Anatomy = serde_json::from_str(&text)?;
    let overrides = arg(args, "--overrides")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("tools/detail_levels/overrides.toml"));
    let overrides_opt = if overrides.exists() {
        Some(overrides.as_path())
    } else if arg(args, "--overrides").is_some() {
        bail!("overrides file not found: {}", overrides.display());
    } else {
        None
    };
    let summary = detail::assign_detail_levels(&mut anatomy, overrides_opt)?;
    std::fs::write(&anat_path, serde_json::to_vec(&anatomy)?)?;
    let report = arg(args, "--report")
        .map(PathBuf::from)
        .unwrap_or_else(|| dir.join("detail_levels_report.csv"));
    detail::write_report(&anatomy, &summary, &report)?;
    println!("detail levels (version {}):", anatomy.detail_level_version);
    for (name, counts) in &summary {
        println!(
            "  {:<36} L1={:<4} L2={:<4} L3={:<4} L4={:<4} L5={:<4} total={}",
            name,
            counts[0],
            counts[1],
            counts[2],
            counts[3],
            counts[4],
            counts.iter().sum::<usize>()
        );
    }
    println!("report: {}", report.display());
    Ok(())
}

fn load_anatomy(dir: &Path) -> Result<anatomy_core::Anatomy> {
    let text = std::fs::read_to_string(dir.join("anatomy.json"))
        .with_context(|| format!("reading {}/anatomy.json", dir.display()))?;
    let mut anatomy: anatomy_core::Anatomy = serde_json::from_str(&text)?;
    let vi_path = dir.join("i18n").join("vi.json");
    if vi_path.exists() {
        let vi = anatomy_data::i18n::ViNames::load(&vi_path)?;
        anatomy_data::i18n::apply_vi(&mut anatomy, &vi);
    }
    Ok(anatomy)
}

fn cmd_export_names(args: &[String]) -> Result<()> {
    let dir = pack_dir(args);
    let anatomy = load_anatomy(&dir)?;
    let entries = anatomy_data::i18n::export_entries(&anatomy);
    let out = arg(args, "--out").map(PathBuf::from).unwrap_or_else(|| dir.join("i18n").join("names_vi.jsonl"));
    anatomy_data::i18n::write_entries_jsonl(&entries, &out)?;
    println!("exported {} entries -> {}", entries.len(), out.display());
    Ok(())
}

fn cmd_import_names(args: &[String]) -> Result<()> {
    let dir = pack_dir(args);
    let file = arg(args, "--file").context("--file is required")?;
    let translations = anatomy_data::i18n::read_translations(Path::new(&file))?;
    let vi_path = dir.join("i18n").join("vi.json");
    let mut vi = anatomy_data::i18n::ViNames::load(&vi_path)?;
    let n = anatomy_data::i18n::merge_translations(&mut vi, &translations)?;
    vi.save(&vi_path)?;
    println!("merged {} translations -> {}", n, vi_path.display());
    Ok(())
}

fn cmd_export_notes(args: &[String]) -> Result<()> {
    let dir = pack_dir(args);
    let anatomy = load_anatomy(&dir)?;
    let sys_filter: Option<u32> = match arg(args, "--system") {
        Some(s) => Some(s.parse().context("--system")?),
        None => None,
    };
    let out = arg(args, "--out")
        .map(PathBuf::from)
        .unwrap_or_else(|| dir.join("i18n").join("notes_vi.jsonl"));
    use std::io::Write;
    let mut file = std::io::BufWriter::new(std::fs::File::create(&out)?);
    let mut count = 0usize;
    for s in &anatomy.structures {
        let Some(nid) = s.note_id else { continue };
        if let Some(num) = sys_filter {
            let has = s
                .systems
                .iter()
                .any(|&i| anatomy.systems.get(i as usize).map(|x| x.number == num).unwrap_or(false));
            if !has {
                continue;
            }
        }
        let Some(n) = anatomy.notes.iter().find(|n| n.id == nid) else { continue };
        let rec = serde_json::json!({
            "key": format!("note:{}", s.slug),
            "structure": s.slug,
            "en": n.title,
            "title_vi": "",
            "text_en": n.text,
            "text_vi": "",
            "system": s.systems.first().and_then(|&i| anatomy.systems.get(i as usize)).map(|x| x.name_en.clone()),
        });
        serde_json::to_writer(&mut file, &rec)?;
        file.write_all(b"\n")?;
        count += 1;
    }
    file.flush()?;
    println!("exported {} notes -> {}", count, out.display());
    Ok(())
}

fn cmd_info(args: &[String]) -> Result<()> {
    let dir = pack_dir(args);
    let anatomy = load_anatomy(&dir)?;
    println!("pack: {} ({})", anatomy.pack_id, anatomy.display_name);
    println!("body_height_m: {:.4}", anatomy.body_height_m);
    println!("systems: {}", anatomy.systems.len());
    for (i, s) in anatomy.systems.iter().enumerate() {
        let n = anatomy
            .structures
            .iter()
            .filter(|st| st.systems.contains(&(i as u16)))
            .count();
        println!("  {}: {} ({} structures)", s.number, s.name(side_lang()), n);
    }
    println!("roots: {}", anatomy.roots.len());
    println!("nodes: {}", anatomy.nodes.len());
    println!("structures: {}", anatomy.structures.len());
    println!("variants: {}", anatomy.structures.iter().filter(|s| s.variant).count());
    println!("notes: {}", anatomy.notes.len());
    println!("materials: {}", anatomy.materials.len());
    println!(
        "triangles: {}",
        anatomy.structures.iter().map(|s| s.triangle_count as u64).sum::<u64>()
    );
    println!("vi names: {}", anatomy.structures.iter().filter(|s| s.name_vi.is_some()).count());
    Ok(())
}

fn side_lang() -> anatomy_core::Lang {
    anatomy_core::Lang::En
}
