// DON'T EDIT , GEN BY base0_gen

use core::future::Future;

use base0_trait::RawErr;

/// Generated raw `mig` contract for module `mig`.
pub trait MigRaw: RawErr {
  fn mig_latest(&self, scope: u8) -> impl Future<Output = Result<Option<u32>, Self::Err>>;
  fn mig_record(&self, scope: u8, ver: u32) -> impl Future<Output = Result<(), Self::Err>>;
}
