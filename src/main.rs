mod app;
mod data;
mod game;
mod kitty;
mod map;
mod mouse;
mod png;
mod stats;

use game::{Game, TimerMode};
use std::process::ExitCode;
use std::time::Duration;

const HELP: &str = "\
geoquiz - name every country of the world, offline, on a map in your terminal

Usage: geoquiz [options]

Options:
  --countdown <minutes>  End the game after this many minutes (default: no
                         limit, the clock counts up)
  --region <name>        Quiz one region only: africa, asia, europe,
                         north-america, south-america or oceania. The map
                         opens on that region.
  --list <196|197>       Country list: 197 (default) or 196 (without Palestine)
  --stats                Print best times, most-missed countries and history
  --force                Run even if the terminal does not look like it
                         supports kitty graphics
  --help                 Show this help

Keys:
  type a country name    accepted as soon as it matches (spaces, case,
                         hyphens and accents are ignored)
  Enter                  accept a held-back abbreviation such as \"UK\"
  Tab                    switch between map and list
  arrows, + and -        pan and zoom
  1-9                    world, Europe, Africa, Asia, North America,
                         South America, Oceania, Caribbean, Middle East
  mouse hover            show the name of a guessed country (and of missed
                         countries once the game is over)
  Esc Esc                give up and show missed countries in red
  Ctrl-C                 quit

Testing:
  --snapshot <file.png>  Render the map to a PNG and exit. Modifiers:
      --size <WxH>       image size (default 1600x800)
      --view <1-9>       camera region to show (same numbers as the keys)
      --found <codes>    comma-separated country codes to mark found, or all
      --reveal           show unfound countries as missed
";

struct Args {
    mode: TimerMode,
    list: usize,
    stats: bool,
    force: bool,
    snapshot: Option<String>,
    size: (usize, usize),
    /// Index into `data::REGIONS` for a region quiz.
    region: Option<usize>,
    /// Snapshot camera: number key of a region in `map::REGIONS`.
    view: Option<usize>,
    found: Vec<String>,
    reveal: bool,
}

fn parse_args() -> Result<Option<Args>, String> {
    let mut args = Args {
        mode: TimerMode::CountUp,
        list: 197,
        stats: false,
        force: false,
        snapshot: None,
        size: (1600, 800),
        region: None,
        view: None,
        found: Vec::new(),
        reveal: false,
    };
    let mut iter = std::env::args().skip(1);
    while let Some(arg) = iter.next() {
        let mut value = || iter.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--help" | "-h" => return Ok(None),
            "--stats" => args.stats = true,
            "--force" => args.force = true,
            "--reveal" => args.reveal = true,
            "--countdown" => {
                let minutes: f64 = value()?
                    .parse()
                    .map_err(|_| "--countdown needs a number of minutes")?;
                if !(minutes > 0.0 && minutes <= 24.0 * 60.0) {
                    return Err("--countdown must be between 0 and 1440 minutes".into());
                }
                args.mode = TimerMode::Countdown(Duration::from_secs_f64(minutes * 60.0));
            }
            "--list" => {
                args.list = match value()?.as_str() {
                    "196" => 196,
                    "197" => 197,
                    _ => return Err("--list must be 196 or 197".into()),
                }
            }
            "--snapshot" => args.snapshot = Some(value()?),
            "--size" => {
                let text = value()?;
                let parsed = text
                    .split_once('x')
                    .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
                args.size = match parsed {
                    Some((w, h)) if w > 0 && h > 0 && w <= 16384 && h <= 16384 => (w, h),
                    _ => return Err("--size must look like 1600x800".into()),
                };
            }
            "--region" => {
                let wanted = game::normalize(&value()?);
                let index = data::REGIONS
                    .iter()
                    .position(|name| game::normalize(name) == wanted);
                args.region = Some(index.ok_or(
                    "--region must be africa, asia, europe, north-america, \
                     south-america or oceania",
                )?);
            }
            "--view" => {
                args.view = match value()?.parse() {
                    Ok(n @ 1..=9) => Some(n),
                    _ => return Err("--view must be 1-9".into()),
                }
            }
            "--found" => args.found = value()?.split(',').map(str::to_uppercase).collect(),
            other => return Err(format!("unknown option {other} (try --help)")),
        }
    }
    Ok(Some(args))
}

fn snapshot(args: &Args, path: &str, countries: &[data::Country], active: Vec<bool>) -> Result<(), String> {
    let map_data = map::MapData::new(countries);
    let mut game = Game::new(countries, active, args.mode);
    for code in &args.found {
        if code == "ALL" {
            (0..countries.len()).for_each(|i| game.mark_found(i));
            continue;
        }
        let index = countries
            .iter()
            .position(|c| &c.code == code)
            .ok_or(format!("unknown country code {code}"))?;
        game.mark_found(index);
    }
    if args.reveal {
        game.give_up();
    }
    let (w, h) = args.size;
    let camera = match (args.view, args.region) {
        (Some(key), _) => key - 1,
        (None, Some(region)) => map::region_index(data::REGIONS[region]).unwrap_or(0),
        (None, None) => 0,
    };
    let view = map::Viewport::fit(&map_data, &map::REGIONS[camera], w, h);
    let options = map::RenderOptions {
        thick_borders: false,
        marker_radius: 5.2,
    };
    let started = std::time::Instant::now();
    let rgb = map::render(&map_data, &view, w, h, &app::country_colors(&game), &options).rgb;
    let took = started.elapsed();
    png::write_rgb(path, &rgb, w, h).map_err(|e| format!("cannot write {path}: {e}"))?;
    println!("rendered {w}x{h} in {took:.1?} -> {path}");
    Ok(())
}

fn run() -> Result<(), String> {
    let Some(args) = parse_args()? else {
        print!("{HELP}");
        return Ok(());
    };
    let countries = data::load();
    let active: Vec<bool> = countries
        .iter()
        .map(|c| {
            (args.list == 197 || c.code != "PSX") && args.region.is_none_or(|r| c.region == r)
        })
        .collect();

    if let Some(path) = &args.snapshot {
        return snapshot(&args, path, &countries, active);
    }
    let stats = stats::Stats::load()?;
    if args.stats {
        stats.print(&countries);
        return Ok(());
    }
    if !args.force && !kitty::supported() {
        return Err("this terminal does not appear to support the kitty graphics protocol.\n\
             Run geoquiz in kitty, Ghostty or WezTerm, or pass --force to try anyway."
            .into());
    }

    let mut app = app::App::new(countries, active, args.mode, stats, args.region);
    let mut terminal = ratatui::init();
    // ratatui restores the screen on panic; mouse reporting must go off too.
    let restore_screen = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = mouse::disable(&mut std::io::stdout());
        restore_screen(info);
    }));
    let result = app.run(&mut terminal);
    let _ = mouse::disable(&mut std::io::stdout());
    let _ = kitty::clear(&mut std::io::stdout());
    ratatui::restore();
    result.map_err(|e| e.to_string())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("geoquiz: {message}");
            ExitCode::FAILURE
        }
    }
}
