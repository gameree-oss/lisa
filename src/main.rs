use std::path::{Path, PathBuf};
use std::process::ExitCode;

use lisa::error::Source;
use lisa::look;
use lisa::read::{MAX_SIZE, Reader};
use lisa::render::{Part, View, only, parts, render};
use lisa::scene::Scene;
use tiny_skia::Pixmap;

const HELP: &str = "\
Lisa draws the pictures that .lconf files describe.

  lisa export FILE         Write the PNG next to the file, or what `export` in it says
      -o OUT.png           Write it here instead
      --size WIDTH         How wide it is, in pixels
  lisa look FILE           Draw it for a quick look, and print where the PNG is
      --part NAME          Zoom in on a part, like `sword.handle`
      --only NAME          Draw that part alone
      --grid               Show the coordinates
      --gray               Without color, to check light and dark
      --sizes              At 192, 96, 48 and 32 pixels, on dark and on light
      --compare REF.png    Next to another picture
      -o, --size           Like for export
  lisa parts FILE          List the named parts, their lines and places
  lisa paste [NAME.png]    Save the picture on the clipboard, to use it in a file
  lisa fonts [WORD]        List the fonts on this computer
  lisa docs                Everything a .lconf file can have

  --set 'gold=#f00'        Replace a named value, for any command with a FILE
";

/// Large enough to judge a picture, and small enough to be cheap for Claude to see.
const LOOK_SIZE: f32 = 640.0;

fn main() -> ExitCode {
    match run(std::env::args().skip(1).collect()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{}", message.trim_end());
            ExitCode::FAILURE
        }
    }
}

#[derive(Default)]
struct Args {
    file: Option<String>,
    out: Option<PathBuf>,
    size: Option<f32>,
    part: Option<String>,
    only: Option<String>,
    compare: Option<PathBuf>,
    sets: Vec<String>,
    grid: bool,
    gray: bool,
    sizes: bool,
}

fn read_args(args: Vec<String>) -> Result<Args, String> {
    let mut out = Args::default();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("`{arg}` needs a value after it"));
        match arg.as_str() {
            "-o" | "--out" => out.out = Some(value()?.into()),
            "--size" => {
                let size = value()?.parse().ok();
                let size = size.filter(|n| (1.0..=MAX_SIZE).contains(n));
                out.size = Some(size.ok_or(format!("`--size` goes from 1 to {MAX_SIZE}"))?);
            }
            "--part" => out.part = Some(value()?),
            "--only" => out.only = Some(value()?),
            "--compare" => out.compare = Some(value()?.into()),
            "--set" => out.sets.push(value()?),
            "--grid" => out.grid = true,
            "--gray" => out.gray = true,
            "--sizes" => out.sizes = true,
            _ if arg.starts_with('-') => {
                return Err(format!(
                    "there's no `{arg}`. `lisa help` shows what there is"
                ));
            }
            _ if out.file.is_none() => out.file = Some(arg),
            _ => return Err(format!("`{arg}` is one file too many")),
        }
    }
    Ok(out)
}

fn run(mut args: Vec<String>) -> Result<(), String> {
    if args.is_empty() {
        print!("{HELP}");
        return Ok(());
    }
    let command = args.remove(0);
    match command.as_str() {
        "help" | "--help" | "-h" => print!("{HELP}"),
        "--version" | "-V" => println!("lisa {}", env!("CARGO_PKG_VERSION")),
        "docs" => print!("{}", include_str!("../docs/lconf.md")),
        "paste" => {
            let name = args.first().map_or("pasted.png", String::as_str);
            let (w, h) = lisa::picture::paste(Path::new(name))?;
            println!("{name} ({w}x{h})");
        }
        "fonts" => {
            let word = args.first().map(|w| w.to_lowercase()).unwrap_or_default();
            for name in lisa::text::families() {
                if name.to_lowercase().contains(&word) {
                    println!("{name}");
                }
            }
        }
        "export" => export(&read_args(args)?)?,
        "look" => look(&read_args(args)?)?,
        "parts" => {
            let loaded = load(&read_args(args)?)?;
            show_parts(&parts(&loaded.scene), &loaded.sources);
        }
        _ => {
            return Err(format!(
                "there's no `lisa {command}`. `lisa help` shows what there is"
            ));
        }
    }
    Ok(())
}

struct Loaded {
    scene: Scene,
    file: PathBuf,
    sources: Vec<Source>,
}

fn load(args: &Args) -> Result<Loaded, String> {
    let name = args.file.as_ref().ok_or("which file? Add its name")?;
    let file = PathBuf::from(name);
    let text = std::fs::read_to_string(&file).map_err(|e| format!("can't read {name}: {e}"))?;
    let folder = file.parent().unwrap_or(Path::new("")).to_owned();
    let mut reader = Reader::new(&folder);
    let mut scene = Err(None);
    for set in &args.sets {
        if let Err(e) = reader.set(set) {
            scene = Err(Some(e));
        }
    }
    if let Err(None) = scene {
        scene = reader.read(name, text).map_err(Some);
    }
    match scene {
        Ok(scene) => Ok(Loaded {
            scene,
            file,
            sources: reader.sources,
        }),
        Err(e) => Err(e.map(|e| e.show(&reader.sources)).unwrap_or_default()),
    }
}

fn save(picture: &Pixmap, path: &Path) -> Result<(), String> {
    let fail = |e: String| format!("can't write {}: {e}", path.display());
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|e| fail(e.to_string()))?;
    }
    picture.save_png(path).map_err(|e| fail(e.to_string()))?;
    let (w, h) = (picture.width(), picture.height());
    println!("{} ({w}x{h})", path.display());
    Ok(())
}

fn export(args: &Args) -> Result<(), String> {
    let Loaded { scene, file, .. } = load(args)?;
    if args.out.is_some() || args.size.is_some() || scene.exports.is_empty() {
        let picture = render(&scene, scene.whole(args.size.unwrap_or(scene.width)))?;
        let out = args.out.clone();
        return save(&picture, &out.unwrap_or_else(|| file.with_extension("png")));
    }
    let folder = file.parent().unwrap_or(Path::new(""));
    for (name, width) in &scene.exports {
        let width = width.map_or(scene.width, |w| w as f32);
        save(&render(&scene, scene.whole(width))?, &folder.join(name))?;
    }
    Ok(())
}

fn look(args: &Args) -> Result<(), String> {
    let Loaded {
        mut scene, file, ..
    } = load(args)?;
    let mut size = args.size.unwrap_or(LOOK_SIZE);
    let mut view = scene.whole(size.min(size * scene.width / scene.height));
    if let Some(name) = &args.part {
        view = zoom(&scene, name, size)?;
    }
    if let Some(name) = &args.only {
        find(&parts(&scene), name)?;
        only(&mut scene.items, name, "");
        scene.background = None;
    }

    let mut picture = if args.sizes {
        let mut all = Vec::new();
        for width in [192.0, 96.0, 48.0, 32.0] {
            all.push(render(&scene, scene.whole(width))?);
        }
        look::sizes(&all).ok_or("the picture is too large")?
    } else {
        if args.compare.is_some() {
            size = size.min(480.0);
            view.scale *= size / (view.w.max(view.h) * view.scale);
        }
        look::checkered(&render(&scene, view)?)
    };
    if args.grid && !args.sizes {
        look::grid(&mut picture, view);
    }
    if let Some(path) = &args.compare {
        let other = lisa::picture::pixmap(path)?;
        let scale = picture.height() as f32 / other.height() as f32;
        let width = (other.width() as f32 * scale).round().max(1.0) as u32;
        let mut same = Pixmap::new(width, picture.height()).ok_or("the picture is too large")?;
        same.draw_pixmap(
            0,
            0,
            other.as_ref(),
            &tiny_skia::PixmapPaint {
                quality: tiny_skia::FilterQuality::Bicubic,
                ..Default::default()
            },
            tiny_skia::Transform::from_scale(scale, scale),
            None,
        );
        let both = [
            ("yours".to_owned(), picture),
            ("compared with".to_owned(), look::checkered(&same)),
        ];
        picture = look::row(&both).ok_or("the picture is too large")?;
    }
    if args.gray {
        look::gray(&mut picture);
    }
    let name = file.file_stem().unwrap_or_default().to_string_lossy();
    let out = args.out.clone().unwrap_or_else(|| {
        let id = std::process::id();
        std::env::temp_dir()
            .join("lisa")
            .join(format!("{name}-{id}.png"))
    });
    save(&picture, &out)
}

fn find<'a>(parts: &'a [Part], name: &str) -> Result<&'a Part, String> {
    parts.iter().find(|p| p.path == name).ok_or_else(|| {
        let hint = lisa::error::suggest(name, parts.iter().map(|p| p.path.as_str()));
        format!("there's no part `{name}`{hint}. `lisa parts` lists them")
    })
}

/// The part, with some room around it.
fn zoom(scene: &Scene, name: &str, size: f32) -> Result<View, String> {
    let parts = parts(scene);
    let Some(b) = find(&parts, name)?.bounds else {
        return Err(format!("`{name}` can't be seen anywhere"));
    };
    let side = b.w.max(b.h) * 1.2;
    Ok(View {
        x: b.x + b.w / 2.0 - side / 2.0,
        y: b.y + b.h / 2.0 - side / 2.0,
        w: side,
        h: side,
        scale: size / side,
    })
}

fn show_parts(parts: &[Part], sources: &[Source]) {
    if parts.is_empty() {
        println!("no part has a name yet. Write one after its kind, like `circle eye {{ ... }}`");
    }
    for part in parts {
        let place = match part.bounds {
            Some(b) => {
                let (x, y) = (b.x + b.w / 2.0, b.y + b.h / 2.0);
                format!("center {x:.0}, {y:.0}  size {:.0}x{:.0}", b.w, b.h)
            }
            None => "can't be seen".into(),
        };
        let name = format!("{}{}", "  ".repeat(part.depth), part.path);
        let (file, line) = (&sources[part.pos.file].name, part.pos.line);
        println!("{name:<32} {:<8} {place}  {file}:{line}", part.kind);
    }
}
