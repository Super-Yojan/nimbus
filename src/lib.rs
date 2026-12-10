pub mod builder;
pub mod config;
pub mod highlight;
pub mod markdown;
pub mod math;
pub mod server;
pub mod template;
pub mod wikilinks;

use std::path::PathBuf;

use config::{SiteConfig, init_workspace};

pub fn run_cli(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("build");
    let rest = if args.len() > 1 { &args[1..] } else { &[] };

    match cmd {
        "init" => {
            let site_dir = parse_site_dir(rest);
            let nimbus_dir = init_workspace(&site_dir)?;
            println!("Initialized Nimbus workspace in `{}`.", nimbus_dir.display());
        }
        "build" => {
            let site_dir = parse_site_dir(rest);
            let cfg = SiteConfig::load(&site_dir)?;
            println!("Building...");
            let built = builder::build(&cfg)?;
            for b in &built {
                println!("  site `{}`: {} post(s) -> {}", b.target.name, b.posts, b.target.out_dir.display());
            }
            println!("Done.");
        }
        "serve" => {
            let site_dir = parse_site_dir(rest);
            let port = parse_port(rest)?;
            let site = parse_flag(rest, "--site");
            let cfg = SiteConfig::load(&site_dir)?;
            server::serve(cfg, port, site.as_deref())?;
        }
        "clean" => {
            let site_dir = parse_site_dir(rest);
            let cfg = SiteConfig::load(&site_dir)?;
            builder::clean(&cfg)?;
            println!("Cleaned build output.");
        }
        "help" | "-h" | "--help" => {
            println!("nimbus — static site generator");
            println!();
            println!("Usage:");
            println!("  nimbus init [site_dir]                  Initialize a .nimbus/ workspace (default: .)");
            println!("  nimbus build [site_dir]                 Build every site: the default into .nimbus/dist/, [sites.NAME] into .nimbus/sites/NAME/");
            println!("  nimbus serve [site_dir] [--port 3000] [--site NAME]");
            println!("                                          Serve a site with WebSocket live reload (default site unless --site)");
            println!("  nimbus clean [site_dir]                 Remove all build output");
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
        if args[i] == "--port" || args[i] == "-p" || args[i] == "--site" {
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

fn parse_flag(args: &[String], flag: &str) -> Option<String> {
    let prefix = format!("{flag}=");
    let mut i = 0;
    while i < args.len() {
        if args[i] == flag {
            return args.get(i + 1).cloned();
        }
        if let Some(v) = args[i].strip_prefix(&prefix) {
            return Some(v.to_string());
        }
        i += 1;
    }
    None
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
