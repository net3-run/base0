// DON'T EDIT , GEN BY base0_gen

use core::future::Future;

use base0_trait::RawErr;

pub struct FxAddArg<'a> {
  pub base_id: u64,
  pub quote_id: u64,
  pub window_ms: u64,
  pub valid_ms: u64,
  pub expires_ms: u64,
  pub rate_e12: u128,
  pub source_ref: &'a str,
}
pub type FxAtRow = (u64, u128, u64, String);
pub type FxCurrencyGetRow = (u64, u8, u8);
pub type FxCurrencyLiRow = (u64, String, u8, u8);
pub type FxGetRow = (u64, u64, u64, u64, u128, String);
pub type FxHistoryRow = (u64, u64, u64, u128, String);

/// Generated raw `fx` contract for module `fx`.
pub trait FxRaw: RawErr {
  fn fx_add(&self, arg: FxAddArg<'_>) -> impl Future<Output = Result<Option<u64>, Self::Err>>;
  fn fx_at(&self, base_id: u64, quote_id: u64, now_ms: u64) -> impl Future<Output = Result<Option<FxAtRow>, Self::Err>>;
  fn fx_currency_disable(&self, id: u64) -> impl Future<Output = Result<bool, Self::Err>>;
  fn fx_currency_enable(&self, id: u64) -> impl Future<Output = Result<bool, Self::Err>>;
  fn fx_currency_get(&self, code: &str) -> impl Future<Output = Result<Option<FxCurrencyGetRow>, Self::Err>>;
  fn fx_currency_li(&self) -> impl Future<Output = Result<Vec<FxCurrencyLiRow>, Self::Err>>;
  fn fx_currency_seed(&self) -> impl Future<Output = Result<(), Self::Err>>;
  fn fx_get(&self, id: u64) -> impl Future<Output = Result<Option<FxGetRow>, Self::Err>>;
  fn fx_history(&self, base_id: u64, quote_id: u64, before_ms: u64) -> impl Future<Output = Result<Vec<FxHistoryRow>, Self::Err>>;
}
