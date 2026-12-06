//! dracut-style initramfs assembly from module directories.
//!
//! A module directory contains:
//!   `files/`   — tree copied verbatim into the image root
//!   `*.sh`     — hook scripts executed in sorted order with `INITRD`
//!                pointing at the staging tree (like dracut's install
//!                hooks that drop generated files into the image)
//!
//! After all modules are installed the staging tree is packed into a
//! cpio image via [`sigmaos_initramfs::pack`].

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Errors during module installation or image build.
#[derive(Debug)]
pub enum ModuleError {
    Io(io::Error),
    /// Module directory does not exist.
    NotADirectory(PathBuf),
    /// A hook script exited non-zero.
    HookFailed {
        script: PathBuf,
        status: String,
    },
    /// Failed to create the staging directory.
    Staging(String),
    Pack(sigmaos_initramfs::pack::PackError),
}

impl fmt::Display for ModuleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "i/o error: {e}"),
            Self::NotADirectory(p) => write!(f, "module dir not found: {}", p.display()),
            Self::HookFailed { script, status } => {
                write!(f, "hook {} failed: {status}", script.display())
            }
            Self::Staging(m) => write!(f, "staging error: {m}"),
            Self::Pack(e) => write!(f, "{e}"),
        }
    }
}
impl std::error::Error for ModuleError {}
impl From<io::Error> for ModuleError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}
impl From<sigmaos_initramfs::pack::PackError> for ModuleError {
    fn from(e: sigmaos_initramfs::pack::PackError) -> Self {
        Self::Pack(e)
    }
}

/// One dracut module: a directory with `files/` payload and `*.sh` hooks.
#[derive(Debug, Clone)]
pub struct Module {
    pub name: String,
    pub dir: PathBuf,
}

/// Ordered set of modules being assembled into an initramfs image.
pub struct DracutBuilder {
    staging: PathBuf,
    modules: Vec<Module>,
}

impl DracutBuilder {
    /// Create a builder with a fresh staging directory under `parent`
    /// (or the system temp dir when `None`).
    pub fn new(parent: Option<&Path>) -> Result<Self, ModuleError> {
        let base = parent
            .map(Path::to_path_buf)
            .unwrap_or_else(std::env::temp_dir);
        let staging = base.join(format!("sigmaos-dracut-{}", std::process::id()));
        fs::create_dir_all(&staging).map_err(|e| ModuleError::Staging(e.to_string()))?;
        Ok(Self {
            staging,
            modules: Vec::new(),
        })
    }

    /// Register a module directory; fails fast if it does not exist.
    pub fn add_module(
        &mut self,
        name: impl Into<String>,
        dir: impl Into<PathBuf>,
    ) -> Result<(), ModuleError> {
        let dir = dir.into();
        if !dir.is_dir() {
            return Err(ModuleError::NotADirectory(dir));
        }
        self.modules.push(Module {
            name: name.into(),
            dir,
        });
        Ok(())
    }

    /// Path of the staging tree modules populate.
    pub fn staging(&self) -> &Path {
        &self.staging
    }

    /// Install every module in order: copy `files/` trees, then run
    /// `*.sh` hooks with `INITRD` set to the staging root.
    pub fn install(&self) -> Result<(), ModuleError> {
        for m in &self.modules {
            let files_dir = m.dir.join("files");
            if files_dir.is_dir() {
                copy_tree(&files_dir, &self.staging)?;
            }
            let mut hooks: Vec<PathBuf> = fs::read_dir(&m.dir)?
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "sh"))
                .collect();
            hooks.sort();
            for hook in hooks {
                let status = Command::new("sh")
                    .arg(&hook)
                    .current_dir(&self.staging)
                    .env("INITRD", &self.staging)
                    .env("MODULE_NAME", &m.name)
                    .status()?;
                if !status.success() {
                    return Err(ModuleError::HookFailed {
                        script: hook,
                        status: status.to_string(),
                    });
                }
            }
        }
        Ok(())
    }

    /// Pack the staged tree into a cpio initramfs image.
    pub fn pack(
        &self,
        out: &Path,
        compression: sigmaos_initramfs::pack::Compression,
    ) -> Result<usize, ModuleError> {
        sigmaos_initramfs::pack::pack_dir_compressed(&self.staging, out, compression)?;
        Ok(self.modules.len())
    }

    /// Remove the staging directory.
    pub fn cleanup(&self) {
        let _ = fs::remove_dir_all(&self.staging);
    }
}

/// Recursively copy `src` into `dst`, preserving relative structure.
/// Symlinks are recreated as symlinks (Unix).
fn copy_tree(src: &Path, dst: &Path) -> io::Result<()> {
    for ent in fs::read_dir(src)? {
        let ent = ent?;
        let target = dst.join(ent.file_name());
        let ft = ent.file_type()?;
        if ft.is_symlink() {
            let link = fs::read_link(ent.path())?;
            #[cfg(unix)]
            std::os::unix::fs::symlink(&link, &target)?;
            #[cfg(not(unix))]
            fs::copy(ent.path(), &target)?;
        } else if ft.is_dir() {
            fs::create_dir_all(&target)?;
            copy_tree(&ent.path(), &target)?;
        } else {
            fs::copy(ent.path(), &target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("dracut-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn install_copies_files_and_runs_hooks_aaa() {
        // Arrange — module with a payload file and a hook that adds one.
        let dir = tmpdir("mod");
        let module = dir.join("mymod");
        fs::create_dir_all(module.join("files/etc")).unwrap();
        fs::write(module.join("files/etc/hostname"), "sigmaos").unwrap();
        fs::write(
            module.join("90-hook.sh"),
            "echo generated > \"$INITRD/etc/generated\"\n",
        )
        .unwrap();
        let mut b = DracutBuilder::new(Some(&dir)).unwrap();
        b.add_module("mymod", &module).unwrap();
        // Act
        b.install().unwrap();
        // Assert
        assert_eq!(
            fs::read_to_string(b.staging().join("etc/hostname")).unwrap(),
            "sigmaos"
        );
        assert_eq!(
            fs::read_to_string(b.staging().join("etc/generated")).unwrap(),
            "generated\n"
        );
        b.cleanup();
    }

    #[test]
    fn rejects_missing_module_dir_aaa() {
        // Arrange
        let dir = tmpdir("missing");
        let mut b = DracutBuilder::new(Some(&dir)).unwrap();
        // Act / Assert
        assert!(matches!(
            b.add_module("ghost", dir.join("nope")),
            Err(ModuleError::NotADirectory(_))
        ));
        b.cleanup();
    }

    #[test]
    fn hook_failure_aborts_aaa() {
        // Arrange
        let dir = tmpdir("hookfail");
        let module = dir.join("bad");
        fs::create_dir_all(&module).unwrap();
        fs::write(module.join("10-fail.sh"), "exit 3\n").unwrap();
        let mut b = DracutBuilder::new(Some(&dir)).unwrap();
        b.add_module("bad", &module).unwrap();
        // Act / Assert
        assert!(matches!(b.install(), Err(ModuleError::HookFailed { .. })));
        b.cleanup();
    }

    #[test]
    fn pack_produces_readable_cpio_aaa() {
        // Arrange
        let dir = tmpdir("pack");
        let module = dir.join("m");
        fs::create_dir_all(module.join("files")).unwrap();
        fs::write(module.join("files/hello.txt"), "hi").unwrap();
        let mut b = DracutBuilder::new(Some(&dir)).unwrap();
        b.add_module("m", &module).unwrap();
        b.install().unwrap();
        let out = dir.join("initramfs.cpio");
        // Act
        b.pack(&out, sigmaos_initramfs::pack::Compression::None)
            .unwrap();
        // Assert — GNU cpio can list it.
        let listing = Command::new("cpio")
            .args(["-it"])
            .stdin(std::fs::File::open(&out).unwrap())
            .output()
            .unwrap();
        assert!(listing.status.success());
        let text = String::from_utf8_lossy(&listing.stdout);
        assert!(text.contains("hello.txt"));
        b.cleanup();
    }
}
