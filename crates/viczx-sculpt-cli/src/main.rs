//! viczx-sculpt: Unix-composable headless 3D modeling CLI for AI agents.
//!
//! Usage:
//!   viczx-sculpt eval [--dialect pipe|compact] [--unit m|cm|mm|um|in|ft] [--strict|--no-strict] [--no-fs] [--allow-import-dir DIR] [--json] [--scene] [--pivot origin|center|base] [--smooth DEG] [--out FILE] [--render PNG] [--draw SVG] [file|-]
//!   viczx-sculpt render [--scene] [--no-fs] [--allow-import-dir DIR] [--size 512] [--view quad|front|back|right|left|top|iso] --out preview.png [file|-]
//!   viczx-sculpt draw [--scene] [--no-fs] [--allow-import-dir DIR] --out blueprint.svg [file|-]
//!   viczx-sculpt inspect [--unit m|cm|mm|um|in|ft] [--yup|--no-yup] [--json] <file.(glb|obj|stl)>
//!   viczx-sculpt spec [--dialect pipe|compact] [--topic TOPIC] [--gbnf]
//!   viczx-sculpt version | --version | -V

use viczx_sculpt_core::{LintOptions, LintProfile, MeshInvariants, Scene, Unit};
use viczx_sculpt_lang::{
    eval_script_typed, spec_topic, Dialect, SPEC_COMPACT, SPEC_PIPE, SPEC_PIPE_GBNF,
};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process;

mod camera;

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Write one line to stdout, returning `false` cleanly when a downstream pipe (`head`, `grep -q`, etc.) closes early.
fn write_stdout_line(line: &str) -> bool {
    let mut out = io::stdout().lock();
    match writeln!(out, "{line}").and_then(|()| out.flush()) {
        Ok(()) => true,
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => false,
        Err(e) => {
            eprintln!("ERR: stdout write failed: {e}");
            process::exit(1);
        }
    }
}

fn print_help() {
    write_stdout_line(&format!(
        "viczx-sculpt {VERSION} — pure-Rust headless 3D polyhedral modeling engine for AI agents\n\
         \n\
         USAGE:\n\
           viczx-sculpt eval [--scene] [--out FILE] [--render PNG] [--view VIEW] [--size 512] [--draw SVG] [--unit UNIT] [--strict|--no-strict] [--no-fs] [--allow-import-dir DIR] [--critique] [--profile general|mechanical|print] [--raw-box] [--pivot origin|center|base] [--smooth DEG] [--json] [--dialect pipe|compact] [--max-faces N] [--max-import-mb N] [--turntable N] [file|-]\n\
           viczx-sculpt lint [--unit UNIT] [--profile general|mechanical|print] [--strict|--no-strict] [--no-fs] [--allow-import-dir DIR] [--raw-box] [--contact-tolerance LEN] [--report-disjoint] [--json] [--dialect pipe|compact] [--max-faces N] [--max-import-mb N] [file|-]\n\
           viczx-sculpt render [--scene] [--no-fs] [--allow-import-dir DIR] [--size 512] [--view quad|front|back|right|left|top|iso] [--turntable N] [--max-faces N] [--max-import-mb N] --out preview.png [file|-]\n\
           viczx-sculpt draw [--scene] [--no-fs] [--allow-import-dir DIR] --out blueprint.svg [file|-]\n\
           viczx-sculpt inspect [--unit m|cm|mm|um|in|ft] [--yup|--no-yup] [--json] <file.(glb|obj|stl)>\n\
           viczx-sculpt spec [--dialect pipe|compact] [--topic deform|curves|uv|remesh|scene] [--gbnf]\n\
           viczx-sculpt version | --version | -V\n\
           viczx-sculpt --help\n\
         \n\
         KEY OPTIONS:\n\
           --scene               Export/render/draw ALL named parts together\n\
                                 (default without --scene exports ONLY the last-modified part)\n\
           --out, -o FILE        Export mesh (.glb, .obj, .stl, .3mf, .step, .dxf, .blend)\n\
           --render PNG          Render studio preview PNG (combine with --scene for full assembly)\n\
           --view VIEW           Preview angle: quad|front|back|right|left|top|iso|hero (default: quad)\n\
           --size PX             Preview PNG size in pixels (default: 512)\n\
           --camera FILE         Render one JSON camera frame (eye, target, up, width, height,\n\
                                 and ortho_height or fov_y_degrees), a list of frames, or a fly-through path\n\
                                 with keys, frames and loop (see docs/reference/cli.md); a .gif --out writes one animation\n\
           --draw SVG            Emit 3-view orthographic blueprint SVG (combine with --scene for full assembly)\n\
           --uv-map PNG          Write the UV layout of every textured part (charts, outlines, part names)\n\
           --bake-dir DIR        Write each textured part's baked maps as DIR/<part>_basecolor|roughmetal|normal.png\n\
           --unit, -u UNIT       Model unit: m|cm|mm|um|in|ft (default: m)\n\
           --quick               With --no-strict: skip the slow overlap checks in the report\n\
           --strict/--no-strict  Enforce watertight manifold geometry (default: --strict)\n\
           --critique            Run deterministic craftsmanship lint & assembly contact checks\n\
           --contact-tolerance L Absolute NEAR_GAP window in model units (default: 5e-4 * scene diagonal)\n\
           --report-disjoint     Also list DISJOINT pairs in the contact graph\n\
           --json                Emit machine-readable JSON observation to stdout\n\
           --pivot MODE          glTF node origin for every part: origin|center|base (default: origin)\n\
           --smooth DEG          Default auto-smooth angle for parts that never call smooth()/flat() (0 = flat)\n\
           --glb-quantize        Scene .glb with int16 positions and int8 normals (KHR_mesh_quantization), about half the vertex data\n\
           --turntable N         Write N PNGs <stem>_000.png .. orbiting Z at 25 deg elevation (needs --render/--out PNG; a .gif target writes one looping GIF)\n\
           --no-ground           Do not draw the soft floor under scenes that sit at z=0\n\
           --max-faces N         Max faces per part and per imported mesh (default: 200000; env VICZX_SCULPT_MAX_FACES)\n\
           --max-import-mb N     Max import file size in MB (default: 32; env VICZX_SCULPT_MAX_IMPORT_MB)\n\
                                 Flags override the env vars.\n\
         \n\
         EXAMPLES:\n\
           viczx-sculpt eval --scene --out scene.glb --render preview.png scene.vzs\n\
           viczx-sculpt spec --topic deform     # also: curves, uv, remesh, scene\n\
         \n\
         EXIT CODES:\n\
           0  Success\n\
           1  Script, I/O, or export error\n\
           2  Invalid CLI usage or flag\n\
           3  Strict manifold/invariant check failed"
    ));
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    apply_env_limits();
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" || args[0] == "help" {
        print_help();
        return;
    }

    // `paint` is `eval --scene` with the model loaded first, so export, render and fs rules are shared.
    let args: Vec<String> = if args[0] == "paint" { paint_to_eval_args(&args[1..]) } else { args };

    match args[0].as_str() {
        "version" | "--version" | "-V" => {
            write_stdout_line(&format!("viczx-sculpt {VERSION}"));
            return;
        }
        "spec" => {
            let mut dialect = Dialect::Pipe;
            let mut gbnf = false;
            let mut topic: Option<String> = None;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--dialect" | "-d" => {
                        if i + 1 >= args.len() {
                            eprintln!("ERR: --dialect requires value (pipe|compact)");
                            process::exit(2);
                        }
                        dialect = Dialect::parse_name(&args[i + 1]).unwrap_or_else(|e| {
                            eprintln!("ERR: {e}");
                            process::exit(2);
                        });
                        i += 2;
                    }
                    "--topic" | "-t" => {
                        if i + 1 >= args.len() {
                            eprintln!("ERR: --topic requires value (deform|curves|uv|remesh|scene)");
                            process::exit(2);
                        }
                        topic = Some(args[i + 1].clone());
                        i += 2;
                    }
                    "--gbnf" => {
                        gbnf = true;
                        i += 1;
                    }
                    arg if arg.starts_with('-') => {
                        eprintln!("ERR: unknown flag '{arg}' for `viczx-sculpt spec`. Run `viczx-sculpt --help`.");
                        process::exit(2);
                    }
                    arg if topic.is_none() => {
                        topic = Some(arg.to_string());
                        i += 1;
                    }
                    arg => {
                        eprintln!("ERR: unexpected argument '{arg}' for `viczx-sculpt spec`. Run `viczx-sculpt --help`.");
                        process::exit(2);
                    }
                }
            }
            if let Some(t) = topic {
                match spec_topic(&t) {
                    Ok(s) => {
                        write_stdout_line(s);
                    }
                    Err(e) => {
                        eprintln!("ERR: {e}");
                        process::exit(2);
                    }
                }
            } else if gbnf {
                write_stdout_line(SPEC_PIPE_GBNF);
            } else {
                write_stdout_line(match dialect {
                    Dialect::Pipe => SPEC_PIPE,
                    Dialect::Compact => SPEC_COMPACT,
                });
            }
            return;
        }
        "inspect" => {
            let mut unit = Unit::default();
            let mut as_json = false;
            let mut yup: Option<bool> = None;
            let mut mesh_file: Option<String> = None;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--unit" | "-u" => {
                        if i + 1 >= args.len() {
                            eprintln!("ERR: --unit requires value (m|cm|mm|um|in|ft)");
                            process::exit(2);
                        }
                        unit = Unit::parse(&args[i + 1]).unwrap_or_else(|e| {
                            eprintln!("ERR: {e}");
                            process::exit(2);
                        });
                        i += 2;
                    }
                    "--json" => {
                        as_json = true;
                        i += 1;
                    }
                    "--yup" => {
                        yup = Some(true);
                        i += 1;
                    }
                    "--no-yup" => {
                        yup = Some(false);
                        i += 1;
                    }
                    arg if arg.starts_with('-') => {
                        eprintln!("ERR: unknown flag '{arg}' for `viczx-sculpt inspect`. Run `viczx-sculpt --help`.");
                        process::exit(2);
                    }
                    arg if mesh_file.is_none() => {
                        mesh_file = Some(arg.to_string());
                        i += 1;
                    }
                    arg => {
                        eprintln!("ERR: unexpected extra argument '{arg}' for `viczx-sculpt inspect`");
                        process::exit(2);
                    }
                }
            }
            let Some(path_str) = mesh_file else {
                eprintln!("ERR: `viczx-sculpt inspect` requires a mesh file (.glb, .obj, or .stl)");
                process::exit(2);
            };
            let path = PathBuf::from(&path_str);
            let t0 = std::time::Instant::now();
            let mut scene = Scene::new();
            scene.unit = unit;
            match scene.load_asset_mesh_with_opts(&path_str, yup) {
                Ok(mesh) => {
                    let inv = MeshInvariants::compute(&mesh);
                    let feats = viczx_sculpt_core::features::extract_features(&mesh);
                    let ms = t0.elapsed().as_secs_f64() * 1000.0;
                    let name = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("mesh");
                    let text = format!(
                        "OK [{ms:.2}ms]\n{}\n{}",
                        inv.summary_line(name),
                        feats.summary(name, unit)
                    );
                    if as_json {
                        write_stdout_line(
                            &serde_json::json!({
                                "ok": true,
                                "elapsed_ms": ms,
                                "part": name,
                                "unit": unit.symbol(),
                                "invariants": inv,
                                "features": feats,
                                "text": text,
                            })
                            .to_string(),
                        );
                    } else {
                        write_stdout_line(&text);
                    }
                }
                Err(e) => {
                    if as_json {
                        write_stdout_line(&serde_json::json!({ "ok": false, "error": e }).to_string());
                    } else {
                        eprintln!("ERR: {e}");
                    }
                    process::exit(1);
                }
            }
            return;
        }
        "eval" | "lint" | "render" | "draw" => {}
        other => {
            eprintln!("ERR: unknown subcommand '{other}'. Run `viczx-sculpt --help`.");
            process::exit(2);
        }
    }

    let is_lint_cmd = args[0] == "lint";
    let is_render_cmd = args[0] == "render";
    let is_draw_cmd = args[0] == "draw";
    let mut dialect = Dialect::Pipe;
    let mut unit: Option<Unit> = None;
    let mut export_settings = viczx_sculpt_core::ExportSettings::default();
    let mut strict = true;
    let mut quick = false;
    let mut allow_fs_import = true;
    let mut fs_import_root: Option<PathBuf> = None;
    let mut critique = is_lint_cmd;
    let mut lint_profile = LintProfile::General;
    let mut include_raw_box = false;
    let mut contact_tolerance: Option<f64> = None;
    let mut report_disjoint = false;
    let mut as_json = false;
    let mut export_scene = false;
    let mut out_path: Option<PathBuf> = None;
    let mut render_path: Option<PathBuf> = None;
    let mut draw_path: Option<PathBuf> = None;
    let mut uv_map_path: Option<PathBuf> = None;
    let mut bake_dir: Option<PathBuf> = None;
    let mut render_size: usize = 512;
    let mut render_view: String = "quad".into();
    let mut camera_path = None;
    let mut turntable_count: Option<usize> = None;
    let mut no_ground = false;
    let mut preset_option = false;
    let mut in_file: Option<String> = None;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--dialect" | "-d" => {
                if i + 1 >= args.len() {
                    eprintln!("ERR: --dialect requires value (pipe|compact)");
                    process::exit(2);
                }
                dialect = Dialect::parse_name(&args[i + 1]).unwrap_or_else(|e| {
                    eprintln!("ERR: {e}");
                    process::exit(2);
                });
                i += 2;
            }
            "--unit" | "-u" => {
                if i + 1 >= args.len() {
                    eprintln!("ERR: --unit requires value (m|cm|mm|um|in|ft)");
                    process::exit(2);
                }
                unit = Some(Unit::parse(&args[i + 1]).unwrap_or_else(|e| {
                    eprintln!("ERR: {e}");
                    process::exit(2);
                }));
                i += 2;
            }
            "--out" | "-o" => {
                if i + 1 >= args.len() {
                    eprintln!("ERR: --out requires path");
                    process::exit(2);
                }
                if is_render_cmd {
                    render_path = Some(PathBuf::from(&args[i + 1]));
                } else if is_draw_cmd {
                    draw_path = Some(PathBuf::from(&args[i + 1]));
                } else {
                    out_path = Some(PathBuf::from(&args[i + 1]));
                }
                i += 2;
            }
            "--render" => {
                if i + 1 >= args.len() {
                    eprintln!("ERR: --render requires PNG path");
                    process::exit(2);
                }
                render_path = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--draw" => {
                if i + 1 >= args.len() {
                    eprintln!("ERR: --draw requires SVG path");
                    process::exit(2);
                }
                draw_path = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--uv-map" => {
                if i + 1 >= args.len() {
                    eprintln!("ERR: --uv-map requires PNG path");
                    process::exit(2);
                }
                uv_map_path = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--bake-dir" => {
                if i + 1 >= args.len() {
                    eprintln!("ERR: --bake-dir requires a directory");
                    process::exit(2);
                }
                bake_dir = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--camera" => {
                camera_path = Some(PathBuf::from(args.get(i + 1).unwrap_or_else(|| {
                    eprintln!("ERR: --camera requires a JSON file");
                    process::exit(2)
                })));
                i += 2;
            }
            "--size" => {
                preset_option = true;
                if i + 1 >= args.len() {
                    eprintln!("ERR: --size requires pixel integer");
                    process::exit(2);
                }
                render_size = args[i + 1].parse().unwrap_or_else(|_| {
                    eprintln!("ERR: invalid --size '{}': expected positive integer", args[i + 1]);
                    process::exit(2);
                });
                if render_size == 0 {
                    eprintln!("ERR: invalid --size '0': expected positive integer");
                    process::exit(2);
                }
                i += 2;
            }
            "--view" => {
                preset_option = true;
                if i + 1 >= args.len() {
                    eprintln!("ERR: --view requires value (quad|front|back|right|left|top|iso)");
                    process::exit(2);
                }
                render_view = args[i + 1].clone();
                i += 2;
            }
            "--strict" => {
                strict = true;
                i += 1;
            }
            "--quick" => {
                quick = true;
                i += 1;
            }
            "--no-strict" => {
                strict = false;
                i += 1;
            }
            "--no-fs" => {
                allow_fs_import = false;
                i += 1;
            }
            "--allow-import-dir" | "--fs-root" => {
                if i + 1 >= args.len() {
                    eprintln!("ERR: {} requires a directory path", args[i]);
                    process::exit(2);
                }
                fs_import_root = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--critique" => {
                critique = true;
                i += 1;
            }
            "--profile" => {
                if i + 1 >= args.len() {
                    eprintln!("ERR: --profile requires value (general|mechanical|print)");
                    process::exit(2);
                }
                lint_profile = LintProfile::parse(&args[i + 1]).unwrap_or_else(|e| {
                    eprintln!("ERR: {e}");
                    process::exit(2);
                });
                critique = true;
                i += 2;
            }
            "--raw-box" => {
                include_raw_box = true;
                i += 1;
            }
            "--contact-tolerance" => {
                if i + 1 >= args.len() {
                    eprintln!("ERR: --contact-tolerance requires a length in model units");
                    process::exit(2);
                }
                match args[i + 1].parse::<f64>() {
                    Ok(t) if t.is_finite() && t > 0.0 => contact_tolerance = Some(t),
                    _ => {
                        eprintln!(
                            "ERR: --contact-tolerance must be a positive finite length (got '{}')",
                            args[i + 1]
                        );
                        process::exit(2);
                    }
                }
                i += 2;
            }
            "--report-disjoint" => {
                report_disjoint = true;
                i += 1;
            }
            "--json" => {
                as_json = true;
                i += 1;
            }
            "--scene" => {
                export_scene = true;
                i += 1;
            }
            "--pivot" => {
                if i + 1 >= args.len() {
                    eprintln!("ERR: --pivot requires value (origin|center|base)");
                    process::exit(2);
                }
                export_settings.pivot = viczx_sculpt_core::Pivot::parse(&args[i + 1]).unwrap_or_else(|e| {
                    eprintln!("ERR: {e}");
                    process::exit(2);
                });
                i += 2;
            }
            "--max-faces" => {
                if i + 1 >= args.len() {
                    eprintln!("ERR: --max-faces requires a positive integer");
                    process::exit(2);
                }
                let n = parse_limit_value("--max-faces", &args[i + 1]);
                viczx_sculpt_core::import::set_import_limits(None, Some(n));
                i += 2;
            }
            "--max-import-mb" => {
                if i + 1 >= args.len() {
                    eprintln!("ERR: --max-import-mb requires a positive integer");
                    process::exit(2);
                }
                let mb = parse_limit_value("--max-import-mb", &args[i + 1]);
                viczx_sculpt_core::import::set_import_limits(Some(mb.saturating_mul(1024 * 1024)), None);
                i += 2;
            }
            "--no-ground" => {
                no_ground = true;
                i += 1;
            }
            "--turntable" => {
                let n = args.get(i + 1).and_then(|v| v.parse::<usize>().ok()).filter(|n| (1..=360).contains(n));
                let Some(n) = n else {
                    eprintln!("ERR: --turntable requires a frame count in 1..=360");
                    process::exit(2);
                };
                turntable_count = Some(n);
                i += 2;
            }
            "--smooth" => {
                let deg = args.get(i + 1).and_then(|v| v.parse::<f64>().ok()).filter(|d| d.is_finite() && *d >= 0.0);
                let Some(deg) = deg else {
                    eprintln!("ERR: --smooth requires an angle in degrees (e.g. 35; 0 = flat)");
                    process::exit(2);
                };
                export_settings.smooth_deg = Some(deg.min(180.0));
                i += 2;
            }
            "--glb-quantize" => {
                export_settings.glb_quantize = true;
                i += 1;
            }
            arg if arg.starts_with('-') && arg != "-" => {
                eprintln!("ERR: unknown flag '{arg}'. Run `viczx-sculpt --help`.");
                process::exit(2);
            }
            arg => {
                if in_file.is_some() {
                    eprintln!("ERR: unexpected extra input file '{arg}' (only one script file is accepted)");
                    process::exit(2);
                }
                in_file = Some(arg.to_string());
                i += 1;
            }
        }
    }

    viczx_sculpt_core::render::set_ground_enabled(!no_ground);
    if turntable_count.is_some() && render_path.is_none() {
        eprintln!("ERR: --turntable requires --render PNG (or --out PNG)");
        process::exit(2);
    }
    if turntable_count.is_some() && camera_path.is_some() {
        eprintln!("ERR: --turntable cannot be combined with --camera");
        process::exit(2);
    }
    if is_render_cmd && render_path.is_none() {
        eprintln!("ERR: `viczx-sculpt render` requires `--out preview.png`");
        process::exit(2);
    }
    if preset_option && camera_path.is_some() {
        eprintln!("ERR: --camera supplies both view and image dimensions");
        process::exit(2)
    }
    if is_draw_cmd && draw_path.is_none() {
        eprintln!("ERR: `viczx-sculpt draw` requires `--out blueprint.svg`");
        process::exit(2);
    }
    if let Some(ref png) = render_path {
        // A turntable may also be written as one animated GIF.
        let gif_turntable = (turntable_count.is_some() || camera_path.is_some()) && png.extension().is_some_and(|e| e.eq_ignore_ascii_case("gif"));
        if !gif_turntable {
            require_extension(if is_render_cmd { "--out" } else { "--render" }, png, "png");
        }
    }
    if let Some(ref svg) = draw_path {
        require_extension(if is_draw_cmd { "--out" } else { "--draw" }, svg, "svg");
    }
    if let Some(ref png) = uv_map_path {
        require_extension("--uv-map", png, "png");
    }

    let fail_io = |msg: String| -> ! {
        if as_json {
            write_stdout_line(&serde_json::json!({ "ok": false, "error": msg }).to_string());
        } else {
            eprintln!("ERR: {msg}");
        }
        process::exit(1);
    };

    let src = match in_file.as_deref() {
        None | Some("-") => {
            let mut buf = String::new();
            if let Err(e) = io::stdin().read_to_string(&mut buf) {
                fail_io(format!("stdin read failed: {e}"));
            }
            buf
        }
        Some(path) => match std::fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) => fail_io(format!("cannot read '{path}': {e}")),
        },
    };

    let mut scene = Scene::new();
    scene.strict_manifold = strict;
    scene.quick_report = quick && !strict;
    scene.allow_fs_import = allow_fs_import;
    scene.fs_import_root = fs_import_root;
    // Script statements `pivot(...)` / `smooth(...)` override these command-line defaults.
    scene.export_settings = export_settings;
    if let Some(u) = unit {
        scene.unit = u;
    }

    match eval_script_typed(&mut scene, dialect, &src) {
        Ok(obs) => {
            let total_objs = scene.part_names().len() + scene.total_instance_count();
            let wrote_any = out_path.is_some() || render_path.is_some() || draw_path.is_some();
            if wrote_any {
                for msg in hidden_part_warnings(&src, export_scene, scene.part_names().len()) {
                    eprintln!("WARN: {msg}");
                }
            }
            if !export_scene && wrote_any && total_objs > 1 {
                let last = scene.last_part_name().unwrap_or("last");
                eprintln!(
                    "NOTE: scene has {total_objs} objects, but exported/rendered only the last part ('{last}') because --scene was not set. Pass --scene to export/render all {total_objs} objects together."
                );
            }
            if export_scene && wrote_any {
                let helpers = scene.consumed_helper_names();
                if !helpers.is_empty() {
                    eprintln!(
                        "NOTE: --scene includes {} consumed helper part(s) [{}]; prefix helpers with '_' or call del() to omit them from multi-part exports.",
                        helpers.len(),
                        helpers.join(", ")
                    );
                }
            }
            let fail_output = |msg: String| -> ! {
                if as_json {
                    write_stdout_line(&serde_json::json!({ "ok": false, "error": msg }).to_string());
                } else {
                    eprintln!("ERR: {msg}");
                }
                process::exit(1);
            };
            if let Some(ref out) = out_path {
                if export_scene {
                    if let Err(e) = scene.export_scene_path(out) {
                        fail_output(format!("scene export failed: {e}"));
                    }
                } else if let Err(e) = scene.export(out, None) {
                    fail_output(format!("export failed: {e}"));
                }
            }
            if let Some(ref png) = render_path {
                let res = if let Some(n) = turntable_count {
                    camera::turntable(&scene, export_scene, png, n, render_size)
                } else if let Some(ref path) = camera_path {
                    camera::render(&scene, export_scene, path, png)
                } else if export_scene {
                    scene.render_preview_scene_view(png, render_size, &render_view)
                } else {
                    scene.render_preview_view(png, None, render_size, &render_view)
                };
                if let Err(e) = res {
                    fail_output(format!("render failed: {e}"));
                }
            }
            if let Some(ref svg) = draw_path {
                let res = if export_scene {
                    scene.export_blueprint_svg_scene(svg)
                } else {
                    scene.export_blueprint_svg(svg, None)
                };
                if let Err(e) = res {
                    fail_output(format!("draw failed: {e}"));
                }
            }
            if uv_map_path.is_some() || bake_dir.is_some() {
                if let Err(e) = write_texture_outputs(&scene, uv_map_path.as_deref(), bake_dir.as_deref()) {
                    fail_output(e);
                }
            }
            let lint_report = if critique {
                let mut opts = LintOptions::for_profile(lint_profile);
                opts.include_raw_box = include_raw_box;
                opts.contact_tolerance = contact_tolerance;
                opts.report_disjoint = report_disjoint;
                Some(scene.lint(opts))
            } else {
                None
            };
            if is_lint_cmd {
                let rep = lint_report.expect("is_lint_cmd forces critique = true");
                if as_json {
                    write_stdout_line(
                        &serde_json::to_string(&rep)
                            .expect("LintReport serialization is infallible"),
                    );
                } else {
                    write_stdout_line(&rep.full_text());
                }
            } else if as_json {
                if let Some(rep) = lint_report {
                    let mut val = serde_json::to_value(&obs)
                        .expect("Observation serialization is infallible");
                    if let Some(obj) = val.as_object_mut() {
                        obj.insert(
                            "lint".into(),
                            serde_json::to_value(&rep)
                                .expect("LintReport serialization is infallible"),
                        );
                    }
                    write_stdout_line(&val.to_string());
                } else {
                    write_stdout_line(
                        &serde_json::to_string(&obs)
                            .expect("Observation serialization is infallible"),
                    );
                }
            } else if write_stdout_line(&obs.text) {
                if let Some(rep) = lint_report {
                    if let Some(crit) = rep.critique_text() {
                        write_stdout_line(&crit);
                    }
                }
            }
            if strict && !obs.ok {
                process::exit(3);
            }
        }
        Err(e) => {
            let msg = e.to_string();
            if as_json {
                write_stdout_line(&serde_json::json!({ "ok": false, "error": msg }).to_string());
            } else {
                eprintln!("ERR: {msg}");
            }
            if strict && e.is_invariant_violation() {
                process::exit(3);
            }
            process::exit(1);
        }
    }
}

/// Parse a positive integer limit flag/env value or exit with a usage error.
/// `paint <model.glb|obj|stl> <script> [--out f] [--render f.png] [--view v] [--size n] [...]`
/// Leading identifier of a script line, when it starts with `_` (a hidden helper name).
fn underscore_ident(line: &str) -> Option<&str> {
    let end = line.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(line.len());
    let ident = &line[..end];
    (ident.len() > 1 && ident.starts_with('_')).then_some(ident)
}

/// Warnings for underscore parts that cannot be exported. Names starting with `_` are helpers and
/// never reach the scene. Warns about every `_name = ...` when a `--scene` export finds no visible
/// part, and about the script's last statement when it is an underscore part.
fn hidden_part_warnings(src: &str, export_scene: bool, visible_parts: usize) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for line in src.lines().map(str::trim) {
        if let Some(ident) = underscore_ident(line) {
            let rest = line[ident.len()..].trim_start();
            let assigns = rest.starts_with('=') && !rest.starts_with("==");
            if assigns && !names.iter().any(|n| n == ident) {
                names.push(ident.to_string());
            }
        }
    }
    let mut warnings: Vec<String> = Vec::new();
    let last = src.lines().map(str::trim).rfind(|l| !l.is_empty() && !l.starts_with('#'));
    let last_hidden = last.and_then(underscore_ident).map(str::to_string);
    let mut hidden: Vec<String> = Vec::new();
    if export_scene && visible_parts == 0 {
        hidden.extend(names.iter().cloned());
    }
    if let Some(name) = last_hidden {
        if !hidden.contains(&name) {
            hidden.push(name);
        }
    }
    for name in hidden {
        warnings.push(format!(
            "'{name}' is hidden because its name starts with '_' (helpers are not exported); rename it to export it"
        ));
    }
    warnings
}

/// becomes `eval --scene <tmp script> ...`, where the temporary script first loads the model
/// (glTF node names become part names; a single-part glTF is also `model`) and then runs the
/// user's lines, which are normally `model = model | paint(...) | layer(...)`.
fn paint_to_eval_args(rest: &[String]) -> Vec<String> {
    const VALUE_FLAGS: &[&str] = &[
        "--out", "-o", "--render", "--view", "--size", "--allow-import-dir", "--fs-root", "--unit", "-u", "--draw",
        "--dialect", "-d", "--camera", "--turntable", "--uv-map", "--bake-dir",
    ];
    let mut positional: Vec<&String> = Vec::new();
    let mut flags: Vec<String> = Vec::new();
    let mut i = 0;
    while i < rest.len() {
        let a = rest[i].as_str();
        if a.starts_with('-') && a != "-" {
            flags.push(rest[i].clone());
            if VALUE_FLAGS.contains(&a) && i + 1 < rest.len() {
                i += 1;
                flags.push(rest[i].clone());
            }
        } else {
            positional.push(&rest[i]);
        }
        i += 1;
    }
    if positional.len() != 2 {
        eprintln!("ERR: usage: viczx-sculpt paint <model.glb|obj|stl> <script> [--out f] [--render f.png] [--view v] [--size n]");
        process::exit(2);
    }
    let model_arg = PathBuf::from(positional[0]);
    let model = if model_arg.is_absolute() {
        model_arg
    } else {
        std::env::current_dir().unwrap_or_default().join(model_arg)
    };
    if !model.is_file() {
        eprintln!("ERR: model not found: {}", model.display());
        process::exit(2);
    }
    let script_src = match std::fs::read_to_string(positional[1]) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("ERR: cannot read '{}': {e}", positional[1]);
            process::exit(2);
        }
    };
    // Forward slashes keep the path free of string escapes in the script language.
    let path_lit = format!("\"{}\"", model.to_string_lossy().replace('\\', "/"));
    let is_glb = model.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("glb"));
    let prelude = if is_glb {
        let names = viczx_sculpt_core::Scene::new().load_glb_parts(&model.to_string_lossy(), None).map(|parts| {
            parts.into_iter().map(|(name, _)| name).collect::<Vec<String>>()
        });
        match names {
            // the single part becomes `model` alone, so it is not exported twice
            Ok(names) if names.len() == 1 && names[0] != "model" => {
                format!("load_scene({path_lit})\nmodel = {0}\ndel(\"{0}\")\n", names[0])
            }
            Ok(names) if names.len() == 1 => format!("load_scene({path_lit})\n"),
            _ => format!("load_scene({path_lit})\n"),
        }
    } else {
        format!("model = load({path_lit})\n")
    };
    let tmp = std::env::temp_dir().join(format!("viczx_paint_{}.vzs", process::id()));
    if let Err(e) = std::fs::write(&tmp, format!("{prelude}{script_src}\n")) {
        eprintln!("ERR: cannot write temporary script '{}': {e}", tmp.display());
        process::exit(2);
    }
    let mut out = vec!["eval".to_string(), "--scene".to_string(), tmp.to_string_lossy().into_owned()];
    out.extend(flags);
    out
}

/// `--uv-map` and `--bake-dir`: the UV layout sheet and the baked PNG maps of every textured part
/// of the scene (helper parts consumed by booleans are skipped).
fn write_texture_outputs(scene: &Scene, uv_map: Option<&Path>, bake_dir: Option<&Path>) -> Result<(), String> {
    let names: Vec<String> = scene.part_names().into_iter().filter(|n| !scene.is_consumed_operand(n)).collect();
    let mut meshes: Vec<(&str, &viczx_sculpt_core::PolyMesh)> = Vec::new();
    for name in &names {
        let mesh = scene.get_part(name).map_err(|e| e.to_string())?;
        meshes.push((name.as_str(), mesh.as_ref()));
    }
    if let Some(path) = uv_map {
        match viczx_sculpt_core::render::uv_layout_png(&meshes)? {
            Some(png) => std::fs::write(path, png).map_err(|e| format!("cannot write {}: {e}", path.display()))?,
            None => eprintln!("NOTE: no part has a texture; --uv-map wrote nothing"),
        }
    }
    if let Some(dir) = bake_dir {
        std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        for (name, mesh) in &meshes {
            let Some(baked) = viczx_sculpt_core::texture::bake(mesh)? else { continue };
            let stem: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
            for (suffix, png) in [("basecolor", &baked.base_color), ("roughmetal", &baked.rough_metal), ("normal", &baked.normal)] {
                let file = dir.join(format!("{stem}_{suffix}.png"));
                std::fs::write(&file, png).map_err(|e| format!("cannot write {}: {e}", file.display()))?;
            }
        }
    }
    Ok(())
}

fn parse_limit_value(flag: &str, raw: &str) -> usize {
    match raw.trim().parse::<usize>() {
        Ok(n) if n > 0 => n,
        _ => {
            eprintln!("ERR: invalid {flag} '{raw}': expected positive integer");
            process::exit(2);
        }
    }
}

/// Apply `VICZX_SCULPT_MAX_FACES` / `VICZX_SCULPT_MAX_IMPORT_MB` (command-line flags override these).
fn apply_env_limits() {
    let faces = std::env::var("VICZX_SCULPT_MAX_FACES")
        .ok()
        .map(|v| parse_limit_value("VICZX_SCULPT_MAX_FACES", &v));
    let bytes = std::env::var("VICZX_SCULPT_MAX_IMPORT_MB")
        .ok()
        .map(|v| parse_limit_value("VICZX_SCULPT_MAX_IMPORT_MB", &v).saturating_mul(1024 * 1024));
    viczx_sculpt_core::import::set_import_limits(bytes, faces);
}

/// Exit with a usage error unless `path` ends in `.{ext}` (any case): the render path always
/// gets PNG bytes and the draw path always gets SVG, whatever the file is called.
fn require_extension(flag: &str, path: &Path, ext: &str) {
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext)) {
        eprintln!("ERR: {flag} expects a .{ext} path (got '{}')", path.display());
        process::exit(2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warns_when_the_last_statement_is_a_hidden_part() {
        let w = hidden_part_warnings("box1 = box(1,1,1)\n_pot = cyl(1,1)", true, 1);
        assert_eq!(w.len(), 1);
        assert!(w[0].starts_with("'_pot' is hidden because its name starts with '_'"), "{w:?}");
    }

    #[test]
    fn warns_for_every_helper_when_no_part_is_visible() {
        let w = hidden_part_warnings("_pot = cyl(1,1)\n_lid = box(1,1,1)\n_lid", true, 0);
        assert_eq!(w.len(), 2, "{w:?}");
    }

    #[test]
    fn silent_when_a_visible_part_exists_and_the_last_statement_is_visible() {
        let w = hidden_part_warnings("_tmp = box(1,1,1)\nbase = _tmp | mat(\"x\")", true, 1);
        assert!(w.is_empty(), "{w:?}");
    }
}
