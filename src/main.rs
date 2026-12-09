mod builder;
mod config;
mod highlight;
mod markdown;
mod server;
mod template;

use std::env;
use std::path::PathBuf;

use config::SiteConfig;

fn main() {
    if let Err(err) = run() {
        eprintln!("error: {}", err);
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("build");
    let rest = if args.len() > 1 { &args[1..] } else { &[] };

    match cmd {
        "build" => {
            let site_dir = parse_site_dir(rest);
            let cfg = SiteConfig::load(&site_dir)?;
            println!("Building site into `{}`...", cfg.out_dir.display());
            builder::build(&cfg)?;
            println!("Done.");
        }
        "serve" => {
            let site_dir = parse_site_dir(rest);
            let port = parse_port(rest)?;
            let cfg = SiteConfig::load(&site_dir)?;
            server::serve(cfg, port)?;
        }
        "clean" => {
            let site_dir = parse_site_dir(rest);
            let cfg = SiteConfig::load(&site_dir)?;
            builder::clean(&cfg)?;
            println!("Cleaned `{}`.", cfg.out_dir.display());
        }
        "help" | "-h" | "--help" => {
            println!("nimbus — static site generator");
            println!();
            println!("Usage:");
            println!("  nimbus build [site_dir]                 Compile site into dist/ (default: .)");
            println!("  nimbus serve [site_dir] [--port 3000]   Serve dist/ with WebSocket live reload");
            println!("  nimbus clean [site_dir]                 Remove dist/");
        }
        other => {
            return Err(format!("Unknown command `{}`. Run with `--help`.", other).into());
        }
    }

    Ok(())
}

fn parse_site_dir(args: &[String]) -> PathBuf {
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--port" || args[i] == "-p" {
            i += 2;
            continue;
        }
        if args[i].starts_with('-') {
            i += 1;
            continue;
        }
        return PathBuf::from(&args[i]);
    }
    PathBuf::from(".")
}

fn parse_port(args: &[String]) -> Result<u16, Box<dyn std::error::Error>> {
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--port" || args[i] == "-p" {
            let val = args.get(i + 1).ok_or("Missing value for --port")?;
            return Ok(val.parse::<u16>()?);
        } else if let Some(val) = args[i].strip_prefix("--port=") {
            return Ok(val.parse::<u16>()?);
        }
        i += 1;
    }
    Ok(3000)
}
