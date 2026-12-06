//! SigmaOS-dracut — CLI over the persistent dracut-item store.
//!
//! Commands:
//!   dracut-item add <id> <name> [kind] [detail]
//!   dracut-item list
//!   event add <id> <subject> [detail] [timestamp]
//!   event list
//!   stats
//!   build --out <img> [--compress none|gzip|zstd] --module <name>=<dir>...
//!        Assemble modules (files/ payload + *.sh hooks) into a cpio initramfs
//!
//! Store location: `--store PATH`, `$SIGMAOS_DRACUT_STORE`, else
//! `$XDG_STATE_HOME/sigmaos/dracut.db`.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use dracut::{Dracut, DracutItem, Event};

fn fail(msg: impl std::fmt::Display) -> ExitCode {
    eprintln!("sigmaos-dracut: {msg}");
    ExitCode::FAILURE
}

fn usage() -> ! {
    eprintln!(
        "usage: sigmaos-dracut [--store PATH] <command>\n\
         \n\
         commands:\n\
         \x20 dracut-item add <id> <name> [kind] [detail]\n\
         \x20 dracut-item list\n\
         \x20 event add <id> <subject> [detail] [timestamp]\n\
         \x20 event list\n\
         \x20 stats\n\
         \x20 build --out <img> [--compress FMT] --module <name>=<dir>..."
    );
    std::process::exit(2);
}

fn store_path(args: &[String]) -> Result<(PathBuf, Vec<String>), ExitCode> {
    let mut path = std::env::var("SIGMAOS_DRACUT_STORE")
        .map(PathBuf::from)
        .ok()
        .or_else(|| {
            std::env::var("XDG_STATE_HOME")
                .ok()
                .map(|d| PathBuf::from(d).join("sigmaos/dracut.db"))
        })
        .or_else(|| {
            std::env::var("HOME")
                .ok()
                .map(|h| PathBuf::from(h).join(".local/state/sigmaos/dracut.db"))
        })
        .unwrap_or_else(|| PathBuf::from("dracut.db"));
    let mut rest = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--store" {
            match it.next() {
                Some(p) => path = PathBuf::from(p),
                None => return Err(fail("--store requires a path")),
            }
        } else {
            rest.push(a.clone());
        }
    }
    Ok((path, rest))
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        usage();
    }
    let (path, rest) = match store_path(&args) {
        Ok(v) => v,
        Err(code) => return code,
    };
    let mut store = match Dracut::load_from(&path) {
        Ok(s) => s,
        Err(e) => return fail(format!("cannot load {}: {e}", path.display())),
    };
    let (cmd, rest) = match rest.split_first() {
        Some((c, sub)) => (c.as_str(), sub),
        None => usage(),
    };

    let mut dirty = false;
    match cmd {
        "dracut-item" => match rest.first().map(String::as_str) {
            Some("add") => {
                let (id, name) = match (rest.get(1), rest.get(2)) {
                    (Some(i), Some(n)) => (i.clone(), n.clone()),
                    _ => usage(),
                };
                let kind = rest.get(3).cloned().unwrap_or_else(|| "default".into());
                let detail = rest.get(4).cloned().unwrap_or_default();
                match store.add_dracut_item(DracutItem {
                    id,
                    name,
                    kind,
                    detail,
                }) {
                    Ok(()) => dirty = true,
                    Err(e) => return fail(e),
                }
            }
            Some("list") => {
                for it in store.dracut_items() {
                    println!("{}\t{}\t{}\t{}", it.id, it.name, it.kind, it.detail);
                }
            }
            _ => usage(),
        },
        "event" => match rest.first().map(String::as_str) {
            Some("add") => {
                let (id, subject) = match (rest.get(1), rest.get(2)) {
                    (Some(i), Some(s)) => (i.clone(), s.clone()),
                    _ => usage(),
                };
                let detail = rest.get(3).cloned().unwrap_or_default();
                let timestamp = match rest.get(4) {
                    Some(t) => match t.parse::<u64>() {
                        Ok(v) => v,
                        Err(_) => return fail(format!("invalid timestamp: {t}")),
                    },
                    None => now(),
                };
                match store.add_event(Event {
                    id,
                    subject,
                    detail,
                    timestamp,
                }) {
                    Ok(()) => dirty = true,
                    Err(e) => return fail(e),
                }
            }
            Some("list") => {
                for e in store.events() {
                    println!("{}\t{}\t{}\t{}", e.id, e.subject, e.timestamp, e.detail);
                }
            }
            _ => usage(),
        },
        "build" => {
            // build --out <img> [--compress none|gzip|zstd] --module <name>=<dir>...
            // [--keep-staging]
            let mut out: Option<PathBuf> = None;
            let mut compress = "none".to_string();
            let mut keep_staging = false;
            let mut modules: Vec<(String, PathBuf)> = Vec::new();
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--out" => {
                        i += 1;
                        match rest.get(i) {
                            Some(p) => out = Some(PathBuf::from(p)),
                            None => return fail("--out requires a path"),
                        }
                    }
                    "--compress" => {
                        i += 1;
                        match rest.get(i) {
                            Some(c) => compress = c.clone(),
                            None => return fail("--compress requires a value"),
                        }
                    }
                    "--keep-staging" => keep_staging = true,
                    "--module" => {
                        i += 1;
                        match rest.get(i) {
                            Some(spec) => match spec.split_once('=') {
                                Some((n, d)) => modules.push((n.to_string(), PathBuf::from(d))),
                                None => {
                                    return fail(format!("--module expects name=dir, got {spec}"))
                                }
                            },
                            None => return fail("--module requires name=dir"),
                        }
                    }
                    other => return fail(format!("unknown build option: {other}")),
                }
                i += 1;
            }
            let out = match out {
                Some(o) => o,
                None => return fail("build requires --out <image>"),
            };
            if modules.is_empty() {
                return fail("build requires at least one --module name=dir");
            }
            let compression: sigmaos_initramfs::pack::Compression = match compress.parse() {
                Ok(c) => c,
                Err(e) => return fail(e),
            };
            let mut builder = match dracut::modules::DracutBuilder::new(None) {
                Ok(b) => b,
                Err(e) => return fail(e),
            };
            for (name, dir) in &modules {
                if let Err(e) = builder.add_module(name.clone(), dir.clone()) {
                    builder.cleanup();
                    return fail(e);
                }
            }
            let result = (|| -> Result<(), dracut::modules::ModuleError> {
                builder.install()?;
                builder.pack(&out, compression)?;
                Ok(())
            })();
            if !keep_staging {
                builder.cleanup();
            }
            match result {
                Ok(()) => {
                    println!("wrote {} ({} module(s))", out.display(), modules.len());
                }
                Err(e) => return fail(e),
            }
        }
        "stats" => {
            println!("dracut-items: {}", store.dracut_item_count());
            println!("events: {}", store.event_count());
        }
        _ => usage(),
    }

    if dirty {
        if let Err(e) = store.save_to(&path) {
            return fail(format!("cannot save {}: {e}", path.display()));
        }
    }
    ExitCode::SUCCESS
}
