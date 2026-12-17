// DON'T EDIT , GEN BY base0_gen

use base0_trait::site0_raw::{Site0Raw};
use hivk::{Func, FuncLib};

pub const VER: u32 = 1;

pub const LAYOUT_HASH: &str = "c705c513c4f6ee91";

pub const LIB: FuncLib = FuncLib::new("base0", include_str!("kv_gen.lua"));

pub const MIG_LIB: FuncLib = FuncLib::new("base0_mig", include_str!("kv_mig.lua"));


use crate::{Base0, Error, error::KvResExt};

impl Site0Raw for Base0 {
  type Err = Error;

}
