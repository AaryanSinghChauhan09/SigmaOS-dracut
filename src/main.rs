//! SigmaOS-dracut — dracut-style initramfs builder CLI.
//!
//! Commands:
//!   build --out <img> [--compress none|gzip|zstd]
//!         [--keep-staging] --module <name>=<dir>...
//!   modules <dir>       list dracut module dirs under <dir>

use std::path::PathBuf;
use std::process::ExitCode;

fn fail(msg: impl std::fmt::Display) -> ExitCode {
    eprintln!("sigmaos-dracut: {msg}");
    ExitCode::FAILURE
}

fn usage() -> ExitCode {
    eprintln!("usage: sigmaos-dracut <build|modules> ...");
    ExitCode::from(2)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        return usage();
    };
    let rest: Vec<String> = args.iter().skip(1).cloned().collect();
    match cmd {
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
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        "modules" => {
            let dir = rest
                .first()
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/usr/lib/dracut/modules.d"));
            match std::fs::read_dir(&dir) {
                Ok(rd) => {
                    for e in rd.flatten() {
                        let p = e.path();
                        if p.is_dir() {
                            println!("{}", e.file_name().to_string_lossy());
                        }
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => fail(format!("cannot read {}: {e}", dir.display())),
            }
        }
        _ => usage(),
    }
}
