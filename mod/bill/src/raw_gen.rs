// DON'T EDIT , GEN BY base0_gen

use core::future::Future;

use base0_trait::{RawErr, stream::Page};

pub type BillByOrgRow = (u64, u64, u64, String, u64, String, u64, u128, u64, u128, u64, u8, u64);
pub type BillByOrgCursor = u64;
pub type BillByProjectRow = (u64, u64, u64, String, u64, String, u64, u128, u64, u128, u64, u8, u64);
pub type BillByProjectCursor = u64;
pub struct BillCloseArg<'a> {
  pub org_id: u64,
  pub period: u32,
  pub policy_id: u64,
  pub end_ms: u64,
  pub last_id: u64,
  pub binding_id: u64,
  pub cpu_us: u128,
  pub live_byte: u64,
  pub byte_day: u128,
  pub amount_minor: u128,
  pub source_ref: &'a str,
}
pub type BillCurrentRow = (u64, u128, u64);
pub struct BillExportArg<'a> {
  pub actor: u64,
  pub org_id: u64,
  pub project_id: u64,
  pub ref_id: u64,
  pub period: u32,
  pub origin: u64,
  pub engine: &'a str,
  pub db_id: u64,
}
pub type BillExportRow = (String, u64, u128, u64, u128);
pub type BillGetRow = (u64, u64, String, u64, u128, u64, u128, u64, u64);
pub type BillHistoryRow = (u32, u64, String, u8, u128, u64, u128, u64, u128);
pub type BillHistoryCursor = u32;
pub type BillInventoryRow = (u64, u64, String, u64, u32, String);
pub type BillInventoryCursor = u64;
pub type BillLossLiRow = (String, u8, u32);
pub type BillMeterPageRow = (u64, u64, u64, String, u64, String, u64, u128, u64, u128, u64, u8, u64);
pub type BillMeterPageCursor = u64;
pub type BillPolicyGetRow = (u64, String, u8, u128, u64, u64, u64, u8, u64);
pub struct BillPolicyOpenArg<'a> {
  pub org_id: u64,
  pub period: u32,
  pub currency: &'a str,
  pub free: u8,
  pub free_cpu_us: u128,
  pub free_byte: u64,
  pub cpu_million_ms_minor: u64,
  pub gb_month_minor: u64,
}
pub struct BillReceiptAddArg<'a> {
  pub org_id: u64,
  pub paid_ms: u64,
  pub book_code: &'a str,
  pub book_atom: u128,
  pub base_code: &'a str,
  pub base_atom: u128,
  pub paid_code: &'a str,
  pub paid_minor: u128,
  pub channel_id: u64,
  pub loss_ppm: u32,
  pub loss_minor: u128,
  pub quote_ref: &'a str,
  pub payment_ref: &'a str,
}
pub type BillReceiptLiRow = (u64, u64, String, u128, String, u128, String, u128, String, u64, u32, u128);
pub struct BillRecordArg<'a> {
  pub period: u32,
  pub project_id: u64,
  pub origin: u64,
  pub engine: &'a str,
  pub db_id: u64,
  pub org_id: u64,
  pub label: &'a str,
  pub as_of_ms: u64,
  pub cpu_us: u128,
  pub live_byte: u64,
  pub byte_day: u128,
  pub share_cnt: u64,
  pub binding_id: u64,
}
pub struct BillScheduleArg<'a> {
  pub actor: u64,
  pub org_id: u64,
  pub project_id: u64,
  pub origin: u64,
  pub engine: &'a str,
  pub db_id: u64,
  pub ref_set: u8,
  pub ref_id: u64,
  pub period: u32,
  pub binding_id: u64,
}
pub struct BillShareAddArg {
  pub org_id: u64,
  pub period: u32,
  pub usage_id: u64,
  pub as_of_ms: u64,
  pub pos: u64,
  pub user_id: u64,
  pub cpu_us: u128,
  pub live_byte: u64,
  pub byte_day: u128,
}
pub type BillSharePageRow = (u64, u64, u128, u64, u128);
pub type BillSharePageCursor = u64;
pub type BillSpendRow = (u64, String, String, u8, u64, u128, u64, u128);
pub type BillSpendCursor = u64;
pub type BillStatementRow = (u64, u64, u64, u128, u64, u128, u128, String);

/// Generated raw `bill` contract for module `bill`.
pub trait BillRaw: RawErr {
  fn bill_access(&self, actor: u64, org_id: u64, project_id: u64) -> impl Future<Output = Result<bool, Self::Err>>;
  fn bill_by_org(&self, actor: u64, period: u32, org_id: u64, after: Option<BillByOrgCursor>, limit: u32) -> impl Future<Output = Result<Page<BillByOrgRow, BillByOrgCursor>, Self::Err>>;
  fn bill_by_project(&self, actor: u64, period: u32, project_id: u64, org_id: u64, after: Option<BillByProjectCursor>, limit: u32) -> impl Future<Output = Result<Page<BillByProjectRow, BillByProjectCursor>, Self::Err>>;
  fn bill_close(&self, arg: BillCloseArg<'_>) -> impl Future<Output = Result<Option<u64>, Self::Err>>;
  fn bill_current(&self, org_id: u64, period: u32) -> impl Future<Output = Result<Option<BillCurrentRow>, Self::Err>>;
  fn bill_estimate(&self, org_id: u64, period: u32, as_of_ms: u64, amount_minor: u128, last_id: u64, binding_id: u64) -> impl Future<Output = Result<bool, Self::Err>>;
  fn bill_export(&self, arg: BillExportArg<'_>) -> impl Future<Output = Result<Option<BillExportRow>, Self::Err>>;
  fn bill_get(&self, period: u32, origin: u64, engine: &str, db_id: u64) -> impl Future<Output = Result<Option<BillGetRow>, Self::Err>>;
  fn bill_history(&self, actor: u64, org_id: u64, after: Option<BillHistoryCursor>, limit: u32) -> impl Future<Output = Result<Page<BillHistoryRow, BillHistoryCursor>, Self::Err>>;
  fn bill_inventory(&self, org_id: u64, period: u32, after: Option<BillInventoryCursor>, limit: u32) -> impl Future<Output = Result<Page<BillInventoryRow, BillInventoryCursor>, Self::Err>>;
  fn bill_loss_get(&self, actor: u64, org_id: u64, channel_id: u64, paid_code: &str) -> impl Future<Output = Result<Option<(u32,)>, Self::Err>>;
  fn bill_loss_li(&self, actor: u64, org_id: u64, channel_id: u64) -> impl Future<Output = Result<Vec<BillLossLiRow>, Self::Err>>;
  fn bill_loss_set(&self, actor: u64, org_id: u64, channel_id: u64, paid_code: &str, loss_ppm: u32) -> impl Future<Output = Result<Option<u64>, Self::Err>>;
  fn bill_meter_page(&self, period: u32, org_id: u64, after: Option<BillMeterPageCursor>, limit: u32) -> impl Future<Output = Result<Page<BillMeterPageRow, BillMeterPageCursor>, Self::Err>>;
  fn bill_policy_get(&self, org_id: u64, period: u32) -> impl Future<Output = Result<Option<BillPolicyGetRow>, Self::Err>>;
  fn bill_policy_limit(&self, actor: u64, org_id: u64, period: u32, limited: u8, cap_minor: u64) -> impl Future<Output = Result<bool, Self::Err>>;
  fn bill_policy_open(&self, arg: BillPolicyOpenArg<'_>) -> impl Future<Output = Result<Option<u64>, Self::Err>>;
  fn bill_price_add(&self, org_id: u64, period: u32, policy_id: u64, product: &str, cpu_million_ms_minor: u64, gb_month_minor: u64) -> impl Future<Output = Result<Option<u64>, Self::Err>>;
  fn bill_price_get(&self, policy_id: u64, category: u8, product: &str) -> impl Future<Output = Result<Option<(u64, u64)>, Self::Err>>;
  fn bill_receipt_add(&self, arg: BillReceiptAddArg<'_>) -> impl Future<Output = Result<Option<u64>, Self::Err>>;
  fn bill_receipt_li(&self, actor: u64, org_id: u64, before_id: u64) -> impl Future<Output = Result<Vec<BillReceiptLiRow>, Self::Err>>;
  fn bill_record(&self, arg: BillRecordArg<'_>) -> impl Future<Output = Result<Option<u64>, Self::Err>>;
  fn bill_schedule(&self, arg: BillScheduleArg<'_>) -> impl Future<Output = Result<Option<u64>, Self::Err>>;
  fn bill_share_add(&self, arg: BillShareAddArg) -> impl Future<Output = Result<Option<u64>, Self::Err>>;
  fn bill_share_page(&self, usage_id: u64, as_of_ms: u64, after: Option<BillSharePageCursor>, limit: u32) -> impl Future<Output = Result<Page<BillSharePageRow, BillSharePageCursor>, Self::Err>>;
  fn bill_spend(&self, actor: u64, period: u32, after: Option<BillSpendCursor>, limit: u32) -> impl Future<Output = Result<Page<BillSpendRow, BillSpendCursor>, Self::Err>>;
  fn bill_statement(&self, actor: u64, org_id: u64, period: u32) -> impl Future<Output = Result<Option<BillStatementRow>, Self::Err>>;
  fn bill_tail(&self, org_id: u64, period: u32) -> impl Future<Output = Result<Option<u64>, Self::Err>>;
}

pub type BillChannelLiRow = (u64, String, u8);
pub type BillChannelLiCursor = u64;

/// Generated raw `bill_channel` contract for module `bill`.
pub trait BillChannelRaw: RawErr {
  fn bill_channel_add(&self, merchant_ref: &str, label: &str) -> impl Future<Output = Result<Option<u64>, Self::Err>>;
  fn bill_channel_currency_set(&self, channel_id: u64, paid_code: &str, enabled: u8) -> impl Future<Output = Result<Option<u64>, Self::Err>>;
  fn bill_channel_get(&self, id: u64) -> impl Future<Output = Result<Option<(String, u8)>, Self::Err>>;
  fn bill_channel_li(&self, after: Option<BillChannelLiCursor>, limit: u32) -> impl Future<Output = Result<Page<BillChannelLiRow, BillChannelLiCursor>, Self::Err>>;
  fn bill_channel_set(&self, id: u64, label: &str, enabled: u8) -> impl Future<Output = Result<bool, Self::Err>>;
}

pub type BillMethodCheckRow = (u64, u64, String);
pub type BillMethodLiRow = (u64, u64, String, u8);
pub type BillMethodLiCursor = u64;
pub type BillMethodLinkedRow = (u64, u64, u64, u32, String, u64);
pub type BillMethodLinkedCursor = u64;
pub type BillMethodQueueRow = (u32, u64, u64, u64, u64, String, u64, String);
pub type BillMethodQueueCursor = (u32, u64);

/// Generated raw `bill_method` contract for module `bill`.
pub trait BillMethodRaw: RawErr {
  fn bill_method_add(&self, actor: u64, channel_id: u64, vault_ref: &str, label: &str) -> impl Future<Output = Result<Option<u64>, Self::Err>>;
  fn bill_method_approve(&self, actor: u64, org_id: u64, id: u64, priority: u32) -> impl Future<Output = Result<bool, Self::Err>>;
  fn bill_method_check(&self, org_id: u64, id: u64, currency: &str, amount_minor: u64) -> impl Future<Output = Result<Option<BillMethodCheckRow>, Self::Err>>;
  fn bill_method_detach(&self, actor: u64, method_id: u64) -> impl Future<Output = Result<bool, Self::Err>>;
  fn bill_method_li(&self, actor: u64, after: Option<BillMethodLiCursor>, limit: u32) -> impl Future<Output = Result<Page<BillMethodLiRow, BillMethodLiCursor>, Self::Err>>;
  fn bill_method_linked(&self, actor: u64, method_id: u64, after: Option<BillMethodLinkedCursor>, limit: u32) -> impl Future<Output = Result<Page<BillMethodLinkedRow, BillMethodLinkedCursor>, Self::Err>>;
  fn bill_method_offer(&self, actor: u64, org_id: u64, method_id: u64, member_id: u64, currency: &str, cap_minor: u64) -> impl Future<Output = Result<Option<u64>, Self::Err>>;
  fn bill_method_queue(&self, actor: u64, org_id: u64, after: Option<BillMethodQueueCursor>, limit: u32) -> impl Future<Output = Result<Page<BillMethodQueueRow, BillMethodQueueCursor>, Self::Err>>;
  fn bill_method_revoke(&self, actor: u64, org_id: u64, id: u64) -> impl Future<Output = Result<bool, Self::Err>>;
}
