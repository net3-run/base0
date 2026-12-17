use std::{
  fs, io,
  ops::Deref,
  path::{Path, PathBuf},
  process, thread,
};

mod lex_parse;
mod lua_exec;
mod plan;

#[ctor::ctor(unsafe)]
fn init() {
  log_init::init();
}

// Keep concurrent nextest and cargo test runs out of each other's fixtures.
struct TestDir(PathBuf);

impl TestDir {
  fn new(name: &str) -> io::Result<Self> {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR"));
    fs::create_dir_all(root)?;
    let pid = process::id();
    let mut n = 0;
    loop {
      let dir = root.join(format!("{name}-{pid}-{n}"));
      match fs::create_dir(&dir) {
        Ok(()) => return Ok(Self(dir)),
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => n += 1,
        Err(err) => return Err(err),
      }
    }
  }
}

impl Deref for TestDir {
  type Target = Path;

  fn deref(&self) -> &Path {
    &self.0
  }
}

impl Drop for TestDir {
  fn drop(&mut self) {
    let cleanup = fs::remove_dir_all(&self.0);
    if !thread::panicking() {
      cleanup.expect("remove generator fixture");
    }
  }
}
