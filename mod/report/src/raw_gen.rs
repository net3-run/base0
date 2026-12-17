// DON'T EDIT , GEN BY base0_gen

use core::future::Future;

use base0_trait::RawErr;

pub type ReportGetRow = (u64, u64, u128, u64, u128, u128, String);
pub struct ReportPublishArg<'a> {
  pub site_id: u64,
  pub org_id: u64,
  pub period: u32,
  pub statement_id: u64,
  pub end_ms: u64,
  pub cpu_us: u128,
  pub live_byte: u64,
  pub byte_day: u128,
  pub amount_minor: u128,
  pub currency: &'a str,
}

/// Generated raw `report` contract for module `report`.
pub trait ReportRaw: RawErr {
  fn report_bind(&self, site_id: u64, org_id: u64) -> impl Future<Output = Result<Option<u64>, Self::Err>>;
  fn report_get(&self, period: u32) -> impl Future<Output = Result<Option<ReportGetRow>, Self::Err>>;
  fn report_owner(&self) -> impl Future<Output = Result<Option<(u64, u64)>, Self::Err>>;
  fn report_publish(&self, arg: ReportPublishArg<'_>) -> impl Future<Output = Result<Option<u64>, Self::Err>>;
}
