// DON'T EDIT , GEN BY base0_gen

use core::future::Future;

pub use base0_trait::RawErr;
pub use base0_audit_raw::raw::{AuditLogByActionCursor, AuditLogByActionRow, AuditLogByDeviceCursor, AuditLogByDeviceRow, AuditLogByIpCursor, AuditLogByIpRow, AuditLogByOpCursor, AuditLogByOpRow, AuditLogByUidCursor, AuditLogByUidRow, AuditLogRaw};
pub use base0_bill_raw::raw::{BillByOrgCursor, BillByOrgRow, BillByProjectCursor, BillByProjectRow, BillChannelLiCursor, BillChannelLiRow, BillChannelRaw, BillCloseArg, BillCurrentRow, BillExportArg, BillExportRow, BillGetRow, BillHistoryCursor, BillHistoryRow, BillInventoryCursor, BillInventoryRow, BillLossLiRow, BillMeterPageCursor, BillMeterPageRow, BillMethodCheckRow, BillMethodLiCursor, BillMethodLiRow, BillMethodLinkedCursor, BillMethodLinkedRow, BillMethodQueueCursor, BillMethodQueueRow, BillMethodRaw, BillPolicyGetRow, BillPolicyOpenArg, BillRaw, BillReceiptAddArg, BillReceiptLiRow, BillRecordArg, BillScheduleArg, BillShareAddArg, BillSharePageCursor, BillSharePageRow, BillSpendCursor, BillSpendRow, BillStatementRow};
pub use base0_fx_raw::raw::{FxAddArg, FxAtRow, FxCurrencyGetRow, FxCurrencyLiRow, FxGetRow, FxHistoryRow, FxRaw};
pub use base0_iam_raw::raw::{IamAdminLiRow, IamAdminRaw, IamAgentRaw, IamDeviceRaw, IamMailLiRow, IamMailPrimaryRow, IamMailRaw, IamSignedRaw, IamUidRaw};
pub use base0_mig_raw::raw::{MigRaw};
pub use base0_org_raw::raw::{OrgJoinedCursor, OrgOwnedCursor, OrgProjectBindArg, OrgProjectDbLiCursor, OrgProjectDbLiRow, OrgProjectFinishArg, OrgProjectGetRow, OrgProjectGrantedCursor, OrgProjectLiCursor, OrgProjectPendingCursor, OrgProjectPendingRow, OrgProjectRaw, OrgProjectRequestArg, OrgProjectRosterCursor, OrgProjectRosterRow, OrgProjectTicketRow, OrgRaw};
pub use base0_report_raw::raw::{ReportGetRow, ReportPublishArg, ReportRaw};

/// Aggregate raw backend contract combining all site data-plane domain traits.
pub trait SiteRaw: AuditLogRaw + BillRaw + BillChannelRaw + BillMethodRaw + FxRaw + IamAdminRaw + IamAgentRaw + IamDeviceRaw + IamMailRaw + IamSignedRaw + IamUidRaw + MigRaw + OrgRaw + OrgProjectRaw + ReportRaw {
  fn close(self) -> impl Future<Output = Result<(), Self::Err>>;
}

#[cfg(feature = "kv")]
pub mod kv_const {
  use hivk::{Func, FuncLib};

  pub const VER: u32 = 1;

  pub const LAYOUT_HASH: &str = "0082586d2fdc239e";

  pub const LIB: FuncLib = FuncLib::new("site_db", include_str!("kv_gen.lua"));

  pub const MIG_LIB: FuncLib = FuncLib::new("site_db_mig", include_str!("kv_mig.lua"));

  pub const AUDIT_LOG_ACTION_ID: Func = Func::rw("audit_log_action_id");
  pub const AUDIT_LOG_ADD: Func = Func::rw("audit_log_add");
  pub const AUDIT_LOG_BY_ACTION: Func = Func::ro("audit_log_by_action");
  pub const AUDIT_LOG_BY_DEVICE: Func = Func::ro("audit_log_by_device");
  pub const AUDIT_LOG_BY_IP: Func = Func::ro("audit_log_by_ip");
  pub const AUDIT_LOG_BY_OP: Func = Func::ro("audit_log_by_op");
  pub const AUDIT_LOG_BY_UID: Func = Func::ro("audit_log_by_uid");
  pub const AUDIT_LOG_PURGE_BEFORE: Func = Func::rw("audit_log_purge_before");
  pub const FX_ADD: Func = Func::rw("fx_add");
  pub const FX_AT: Func = Func::ro("fx_at");
  pub const FX_CURRENCY_DISABLE: Func = Func::rw("fx_currency_disable");
  pub const FX_CURRENCY_ENABLE: Func = Func::rw("fx_currency_enable");
  pub const FX_CURRENCY_GET: Func = Func::ro("fx_currency_get");
  pub const FX_CURRENCY_LI: Func = Func::ro("fx_currency_li");
  pub const FX_CURRENCY_SEED: Func = Func::rw("fx_currency_seed");
  pub const FX_GET: Func = Func::ro("fx_get");
  pub const FX_HISTORY: Func = Func::ro("fx_history");
  pub const IAM_ADMIN_LI: Func = Func::ro("iam_admin_li");
  pub const IAM_ADMIN_RM: Func = Func::rw("iam_admin_rm");
  pub const IAM_ADMIN_ROLE: Func = Func::ro("iam_admin_role");
  pub const IAM_ADMIN_SET: Func = Func::rw("iam_admin_set");
  pub const IAM_AGENT_GET: Func = Func::ro("iam_agent_get");
  pub const IAM_AGENT_ID_BY_HASH: Func = Func::ro("iam_agent_id_by_hash");
  pub const IAM_AGENT_INTERN: Func = Func::rw("iam_agent_intern");
  pub const IAM_DEVICE_ADD: Func = Func::rw("iam_device_add");
  pub const IAM_DEVICE_BY_TOKEN: Func = Func::ro("iam_device_by_token");
  pub const IAM_DEVICE_RM: Func = Func::rw("iam_device_rm");
  pub const IAM_DEVICE_SET_AGENT: Func = Func::rw("iam_device_set_agent");
  pub const IAM_MAIL_BIND: Func = Func::rw("iam_mail_bind");
  pub const IAM_MAIL_INTERN: Func = Func::rw("iam_mail_intern");
  pub const IAM_MAIL_LI: Func = Func::ro("iam_mail_li");
  pub const IAM_MAIL_PRIMARY: Func = Func::ro("iam_mail_primary");
  pub const IAM_MAIL_SET_PRIMARY: Func = Func::rw("iam_mail_set_primary");
  pub const IAM_MAIL_UID_BY_ADDR: Func = Func::ro("iam_mail_uid_by_addr");
  pub const IAM_MAIL_UNBIND: Func = Func::rw("iam_mail_unbind");
  pub const IAM_SIGNED_CUR_UID: Func = Func::ro("iam_signed_cur_uid");
  pub const IAM_SIGNED_DEVICE_LI: Func = Func::ro("iam_signed_device_li");
  pub const IAM_SIGNED_HISTORY_UID_LI: Func = Func::ro("iam_signed_history_uid_li");
  pub const IAM_SIGNED_SIGN_IN: Func = Func::rw("iam_signed_sign_in");
  pub const IAM_SIGNED_SIGN_OUT: Func = Func::rw("iam_signed_sign_out");
  pub const IAM_SIGNED_SIGN_OUT_DEVICE: Func = Func::rw("iam_signed_sign_out_device");
  pub const IAM_SIGNED_SIGN_OUT_UID: Func = Func::rw("iam_signed_sign_out_uid");
  pub const IAM_SIGNED_UID_LI: Func = Func::ro("iam_signed_uid_li");
  pub const IAM_UID_ADD: Func = Func::rw("iam_uid_add");
  pub const IAM_UID_GET: Func = Func::ro("iam_uid_get");
  pub const IAM_UID_RENAME: Func = Func::rw("iam_uid_rename");
  pub const MIG_LATEST: Func = Func::ro("mig_latest");
  pub const MIG_RECORD: Func = Func::rw("mig_record");
  pub const ORG_JOINED: Func = Func::ro("org_joined");
  pub const ORG_OWNED: Func = Func::ro("org_owned");
  pub const ORG_PROJECT_BIND: Func = Func::rw("org_project_bind");
  pub const ORG_PROJECT_CAP: Func = Func::ro("org_project_cap");
  pub const ORG_PROJECT_CLAIM: Func = Func::rw("org_project_claim");
  pub const ORG_PROJECT_CLEAR_CAP: Func = Func::rw("org_project_clear_cap");
  pub const ORG_PROJECT_DB_LI: Func = Func::ro("org_project_db_li");
  pub const ORG_PROJECT_ENSURE: Func = Func::rw("org_project_ensure");
  pub const ORG_PROJECT_FINISH: Func = Func::rw("org_project_finish");
  pub const ORG_PROJECT_GET: Func = Func::ro("org_project_get");
  pub const ORG_PROJECT_GRANTED: Func = Func::ro("org_project_granted");
  pub const ORG_PROJECT_JOIN_ORG: Func = Func::rw("org_project_join_org");
  pub const ORG_PROJECT_LEAVE_ORG: Func = Func::rw("org_project_leave_org");
  pub const ORG_PROJECT_LI: Func = Func::ro("org_project_li");
  pub const ORG_PROJECT_MEMBER: Func = Func::ro("org_project_member");
  pub const ORG_PROJECT_OPEN: Func = Func::rw("org_project_open");
  pub const ORG_PROJECT_ORG: Func = Func::ro("org_project_org");
  pub const ORG_PROJECT_PENDING: Func = Func::ro("org_project_pending");
  pub const ORG_PROJECT_REQUEST: Func = Func::rw("org_project_request");
  pub const ORG_PROJECT_RESOLVE: Func = Func::ro("org_project_resolve");
  pub const ORG_PROJECT_REVOKE: Func = Func::rw("org_project_revoke");
  pub const ORG_PROJECT_ROLE: Func = Func::ro("org_project_role");
  pub const ORG_PROJECT_ROSTER: Func = Func::ro("org_project_roster");
  pub const ORG_PROJECT_SET_CAP: Func = Func::rw("org_project_set_cap");
  pub const ORG_PROJECT_SET_ROLE: Func = Func::rw("org_project_set_role");
  pub const ORG_PROJECT_TICKET: Func = Func::ro("org_project_ticket");
  pub const BILL_ACCESS: Func = Func::ro("bill_access");
  pub const BILL_BY_ORG: Func = Func::ro("bill_by_org");
  pub const BILL_BY_PROJECT: Func = Func::ro("bill_by_project");
  pub const BILL_CLOSE: Func = Func::rw("bill_close");
  pub const BILL_CURRENT: Func = Func::ro("bill_current");
  pub const BILL_ESTIMATE: Func = Func::rw("bill_estimate");
  pub const BILL_EXPORT: Func = Func::ro("bill_export");
  pub const BILL_GET: Func = Func::ro("bill_get");
  pub const BILL_HISTORY: Func = Func::ro("bill_history");
  pub const BILL_INVENTORY: Func = Func::ro("bill_inventory");
  pub const BILL_LOSS_GET: Func = Func::ro("bill_loss_get");
  pub const BILL_LOSS_LI: Func = Func::ro("bill_loss_li");
  pub const BILL_LOSS_SET: Func = Func::rw("bill_loss_set");
  pub const BILL_METER_PAGE: Func = Func::ro("bill_meter_page");
  pub const BILL_POLICY_GET: Func = Func::ro("bill_policy_get");
  pub const BILL_POLICY_LIMIT: Func = Func::rw("bill_policy_limit");
  pub const BILL_POLICY_OPEN: Func = Func::rw("bill_policy_open");
  pub const BILL_PRICE_ADD: Func = Func::rw("bill_price_add");
  pub const BILL_PRICE_GET: Func = Func::ro("bill_price_get");
  pub const BILL_RECEIPT_ADD: Func = Func::rw("bill_receipt_add");
  pub const BILL_RECEIPT_LI: Func = Func::ro("bill_receipt_li");
  pub const BILL_RECORD: Func = Func::rw("bill_record");
  pub const BILL_SCHEDULE: Func = Func::rw("bill_schedule");
  pub const BILL_SHARE_ADD: Func = Func::rw("bill_share_add");
  pub const BILL_SHARE_PAGE: Func = Func::ro("bill_share_page");
  pub const BILL_SPEND: Func = Func::ro("bill_spend");
  pub const BILL_STATEMENT: Func = Func::ro("bill_statement");
  pub const BILL_TAIL: Func = Func::ro("bill_tail");
  pub const BILL_CHANNEL_ADD: Func = Func::rw("bill_channel_add");
  pub const BILL_CHANNEL_CURRENCY_SET: Func = Func::rw("bill_channel_currency_set");
  pub const BILL_CHANNEL_GET: Func = Func::ro("bill_channel_get");
  pub const BILL_CHANNEL_LI: Func = Func::ro("bill_channel_li");
  pub const BILL_CHANNEL_SET: Func = Func::rw("bill_channel_set");
  pub const BILL_METHOD_ADD: Func = Func::rw("bill_method_add");
  pub const BILL_METHOD_APPROVE: Func = Func::rw("bill_method_approve");
  pub const BILL_METHOD_CHECK: Func = Func::ro("bill_method_check");
  pub const BILL_METHOD_DETACH: Func = Func::rw("bill_method_detach");
  pub const BILL_METHOD_LI: Func = Func::ro("bill_method_li");
  pub const BILL_METHOD_LINKED: Func = Func::ro("bill_method_linked");
  pub const BILL_METHOD_OFFER: Func = Func::rw("bill_method_offer");
  pub const BILL_METHOD_QUEUE: Func = Func::ro("bill_method_queue");
  pub const BILL_METHOD_REVOKE: Func = Func::rw("bill_method_revoke");
  pub const REPORT_BIND: Func = Func::rw("report_bind");
  pub const REPORT_GET: Func = Func::ro("report_get");
  pub const REPORT_OWNER: Func = Func::ro("report_owner");
  pub const REPORT_PUBLISH: Func = Func::rw("report_publish");
}

#[cfg(feature = "pg")]
mod pg_impl {
  use std::net::IpAddr;
  use base0_sql::site;
  use base0_trait::stream::Page;
  use hipg::{Conn, Executor};
  use hipg::pgext::{U8, U32, U64, U128};

  use super::*;
  use crate::pg::{PgErr, PgRaw};

  impl<C: Executor> RawErr for PgRaw<C> {
    type Err = PgErr;
  }

  impl<C: Executor> AuditLogRaw for PgRaw<C> {
    async fn audit_log_action_id(&self, name: &str) -> Result<u64, PgErr> {
      let val: U64 = self.0.one0(site::AUDIT_LOG_ACTION_ID, (name,)).await.map_err(PgErr::Pg)?;
      Ok(val.get())
    }
    async fn audit_log_add(&self, uid: u64, device_id: u64, action: &str, op_id: u64, ip: Option<IpAddr>, val: &[u8]) -> Result<u64, PgErr> {
      let val: U64 = self.0.one0(site::AUDIT_LOG_ADD, (U64(uid), U64(device_id), action, U64(op_id), ip, val)).await.map_err(PgErr::Pg)?;
      Ok(val.get())
    }
    async fn audit_log_by_action(&self, action: &str, after: Option<AuditLogByActionCursor>, limit: u32) -> Result<Page<AuditLogByActionRow, AuditLogByActionCursor>, PgErr> {
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(PgErr::Limit("LIMIT exceeds max_limit"));
      }
      let fetch_lim = i64::from(limit) + 1;
      let mut raw_li = match after {
        None => self.0.li(site::AUDIT_LOG_BY_ACTION_FIRST, (action, fetch_lim)).await.map_err(PgErr::Pg)?,
        Some(cur) => self.0.li(site::AUDIT_LOG_BY_ACTION_NEXT, (action, fetch_lim, U64(cur.0), U64(cur.1))).await.map_err(PgErr::Pg)?,
      };
      let has_more = raw_li.len() > limit as usize;
      if has_more {
        raw_li.truncate(limit as usize);
      }
      let next = has_more.then(|| raw_li.last().map(|r| (r.get::<_, U64>(6).get(), r.get::<_, U64>(0).get()))).flatten();
      let row_li = raw_li.into_iter().map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U64>(1).get(), r.get::<_, U64>(2).get(), r.get::<_, U64>(3).get(), r.get(4), r.get::<_, U64>(5).get(), r.get::<_, U64>(6).get(), r.get(7), r.get(8), r.get::<_, U8>(9).get(), r.get::<_, U64>(10).get(), r.get::<_, U64>(11).get(), r.get::<_, U64>(12).get())).collect();
      Ok(Page { row_li, next })
    }
    async fn audit_log_by_device(&self, device_id: u64, after: Option<AuditLogByDeviceCursor>, limit: u32) -> Result<Page<AuditLogByDeviceRow, AuditLogByDeviceCursor>, PgErr> {
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(PgErr::Limit("LIMIT exceeds max_limit"));
      }
      let fetch_lim = i64::from(limit) + 1;
      let mut raw_li = match after {
        None => self.0.li(site::AUDIT_LOG_BY_DEVICE_FIRST, (U64(device_id), fetch_lim)).await.map_err(PgErr::Pg)?,
        Some(cur) => self.0.li(site::AUDIT_LOG_BY_DEVICE_NEXT, (U64(device_id), fetch_lim, U64(cur.0), U64(cur.1))).await.map_err(PgErr::Pg)?,
      };
      let has_more = raw_li.len() > limit as usize;
      if has_more {
        raw_li.truncate(limit as usize);
      }
      let next = has_more.then(|| raw_li.last().map(|r| (r.get::<_, U64>(6).get(), r.get::<_, U64>(0).get()))).flatten();
      let row_li = raw_li.into_iter().map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U64>(1).get(), r.get::<_, U64>(2).get(), r.get::<_, U64>(3).get(), r.get(4), r.get::<_, U64>(5).get(), r.get::<_, U64>(6).get(), r.get(7), r.get(8), r.get::<_, U8>(9).get(), r.get::<_, U64>(10).get(), r.get::<_, U64>(11).get(), r.get::<_, U64>(12).get())).collect();
      Ok(Page { row_li, next })
    }
    async fn audit_log_by_ip(&self, ip: Option<IpAddr>, after: Option<AuditLogByIpCursor>, limit: u32) -> Result<Page<AuditLogByIpRow, AuditLogByIpCursor>, PgErr> {
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(PgErr::Limit("LIMIT exceeds max_limit"));
      }
      let fetch_lim = i64::from(limit) + 1;
      let mut raw_li = match after {
        None => self.0.li(site::AUDIT_LOG_BY_IP_FIRST, (ip, fetch_lim)).await.map_err(PgErr::Pg)?,
        Some(cur) => self.0.li(site::AUDIT_LOG_BY_IP_NEXT, (ip, fetch_lim, U64(cur.0), U64(cur.1))).await.map_err(PgErr::Pg)?,
      };
      let has_more = raw_li.len() > limit as usize;
      if has_more {
        raw_li.truncate(limit as usize);
      }
      let next = has_more.then(|| raw_li.last().map(|r| (r.get::<_, U64>(6).get(), r.get::<_, U64>(0).get()))).flatten();
      let row_li = raw_li.into_iter().map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U64>(1).get(), r.get::<_, U64>(2).get(), r.get::<_, U64>(3).get(), r.get(4), r.get::<_, U64>(5).get(), r.get::<_, U64>(6).get(), r.get(7), r.get(8), r.get::<_, U8>(9).get(), r.get::<_, U64>(10).get(), r.get::<_, U64>(11).get(), r.get::<_, U64>(12).get())).collect();
      Ok(Page { row_li, next })
    }
    async fn audit_log_by_op(&self, op_id: u64, after: Option<AuditLogByOpCursor>, limit: u32) -> Result<Page<AuditLogByOpRow, AuditLogByOpCursor>, PgErr> {
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(PgErr::Limit("LIMIT exceeds max_limit"));
      }
      let fetch_lim = i64::from(limit) + 1;
      let mut raw_li = match after {
        None => self.0.li(site::AUDIT_LOG_BY_OP_FIRST, (U64(op_id), fetch_lim)).await.map_err(PgErr::Pg)?,
        Some(cur) => self.0.li(site::AUDIT_LOG_BY_OP_NEXT, (U64(op_id), fetch_lim, U64(cur.0), U64(cur.1))).await.map_err(PgErr::Pg)?,
      };
      let has_more = raw_li.len() > limit as usize;
      if has_more {
        raw_li.truncate(limit as usize);
      }
      let next = has_more.then(|| raw_li.last().map(|r| (r.get::<_, U64>(6).get(), r.get::<_, U64>(0).get()))).flatten();
      let row_li = raw_li.into_iter().map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U64>(1).get(), r.get::<_, U64>(2).get(), r.get::<_, U64>(3).get(), r.get(4), r.get::<_, U64>(5).get(), r.get::<_, U64>(6).get(), r.get(7), r.get(8), r.get::<_, U8>(9).get(), r.get::<_, U64>(10).get(), r.get::<_, U64>(11).get(), r.get::<_, U64>(12).get())).collect();
      Ok(Page { row_li, next })
    }
    async fn audit_log_by_uid(&self, uid: u64, after: Option<AuditLogByUidCursor>, limit: u32) -> Result<Page<AuditLogByUidRow, AuditLogByUidCursor>, PgErr> {
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(PgErr::Limit("LIMIT exceeds max_limit"));
      }
      let fetch_lim = i64::from(limit) + 1;
      let mut raw_li = match after {
        None => self.0.li(site::AUDIT_LOG_BY_UID_FIRST, (U64(uid), fetch_lim)).await.map_err(PgErr::Pg)?,
        Some(cur) => self.0.li(site::AUDIT_LOG_BY_UID_NEXT, (U64(uid), fetch_lim, U64(cur.0), U64(cur.1))).await.map_err(PgErr::Pg)?,
      };
      let has_more = raw_li.len() > limit as usize;
      if has_more {
        raw_li.truncate(limit as usize);
      }
      let next = has_more.then(|| raw_li.last().map(|r| (r.get::<_, U64>(6).get(), r.get::<_, U64>(0).get()))).flatten();
      let row_li = raw_li.into_iter().map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U64>(1).get(), r.get::<_, U64>(2).get(), r.get::<_, U64>(3).get(), r.get(4), r.get::<_, U64>(5).get(), r.get::<_, U64>(6).get(), r.get(7), r.get(8), r.get::<_, U8>(9).get(), r.get::<_, U64>(10).get(), r.get::<_, U64>(11).get(), r.get::<_, U64>(12).get())).collect();
      Ok(Page { row_li, next })
    }
    async fn audit_log_purge_before(&self, before_ts: u64, limit: i64) -> Result<u64, PgErr> {
      if limit < 0 || limit > i64::from(1000u32) {
        return Err(PgErr::Limit("LIMIT out of range"));
      }
      let val: U64 = self.0.one0(site::AUDIT_LOG_PURGE_BEFORE, (U64(before_ts), limit)).await.map_err(PgErr::Pg)?;
      Ok(val.get())
    }
  }

  impl<C: Executor> BillRaw for PgRaw<C> {
    async fn bill_access(&self, actor: u64, org_id: u64, project_id: u64) -> Result<bool, PgErr> {
      self.0.one0(site::BILL_ACCESS, (U64(actor), U64(org_id), U64(project_id))).await.map_err(PgErr::Pg)
    }
    async fn bill_by_org(&self, actor: u64, period: u32, org_id: u64, after: Option<BillByOrgCursor>, limit: u32) -> Result<Page<BillByOrgRow, BillByOrgCursor>, PgErr> {
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(PgErr::Limit("LIMIT exceeds max_limit"));
      }
      let fetch_lim = i64::from(limit) + 1;
      let mut raw_li = match after {
        None => self.0.li(site::BILL_BY_ORG_FIRST, (U64(actor), U32(period), U64(org_id), fetch_lim)).await.map_err(PgErr::Pg)?,
        Some(cur) => self.0.li(site::BILL_BY_ORG_NEXT, (U64(actor), U32(period), U64(org_id), fetch_lim, U64(cur))).await.map_err(PgErr::Pg)?,
      };
      let has_more = raw_li.len() > limit as usize;
      if has_more {
        raw_li.truncate(limit as usize);
      }
      let next = has_more.then(|| raw_li.last().map(|r| r.get::<_, U64>(0).get())).flatten();
      let row_li = raw_li.into_iter().map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U64>(1).get(), r.get::<_, U64>(2).get(), r.get(3), r.get::<_, U64>(4).get(), r.get(5), r.get::<_, U64>(6).get(), r.get::<_, U128>(7).get(), r.get::<_, U64>(8).get(), r.get::<_, U128>(9).get(), r.get::<_, U64>(10).get(), r.get::<_, U8>(11).get(), r.get::<_, U64>(12).get())).collect();
      Ok(Page { row_li, next })
    }
    async fn bill_by_project(&self, actor: u64, period: u32, project_id: u64, org_id: u64, after: Option<BillByProjectCursor>, limit: u32) -> Result<Page<BillByProjectRow, BillByProjectCursor>, PgErr> {
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(PgErr::Limit("LIMIT exceeds max_limit"));
      }
      let fetch_lim = i64::from(limit) + 1;
      let mut raw_li = match after {
        None => self.0.li(site::BILL_BY_PROJECT_FIRST, (U64(actor), U32(period), U64(project_id), U64(org_id), fetch_lim)).await.map_err(PgErr::Pg)?,
        Some(cur) => self.0.li(site::BILL_BY_PROJECT_NEXT, (U64(actor), U32(period), U64(project_id), U64(org_id), fetch_lim, U64(cur))).await.map_err(PgErr::Pg)?,
      };
      let has_more = raw_li.len() > limit as usize;
      if has_more {
        raw_li.truncate(limit as usize);
      }
      let next = has_more.then(|| raw_li.last().map(|r| r.get::<_, U64>(0).get())).flatten();
      let row_li = raw_li.into_iter().map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U64>(1).get(), r.get::<_, U64>(2).get(), r.get(3), r.get::<_, U64>(4).get(), r.get(5), r.get::<_, U64>(6).get(), r.get::<_, U128>(7).get(), r.get::<_, U64>(8).get(), r.get::<_, U128>(9).get(), r.get::<_, U64>(10).get(), r.get::<_, U8>(11).get(), r.get::<_, U64>(12).get())).collect();
      Ok(Page { row_li, next })
    }
    async fn bill_close(&self, arg: BillCloseArg<'_>) -> Result<Option<u64>, PgErr> {
let BillCloseArg {org_id,period,policy_id,end_ms,last_id,binding_id,cpu_us,live_byte,byte_day,amount_minor,source_ref,} = arg;
      let val: Option<U64> = self.0.one0(site::BILL_CLOSE, (U64(org_id), U32(period), U64(policy_id), U64(end_ms), U64(last_id), U64(binding_id), U128(cpu_us), U64(live_byte), U128(byte_day), U128(amount_minor), source_ref)).await.map_err(PgErr::Pg)?;
      Ok(val.map(U64::get))
    }
    async fn bill_current(&self, org_id: u64, period: u32) -> Result<Option<BillCurrentRow>, PgErr> {
      let row = self.0.opt(site::BILL_CURRENT, (U64(org_id), U32(period))).await.map_err(PgErr::Pg)?;
      Ok(row.map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U128>(1).get(), r.get::<_, U64>(2).get())))
    }
    async fn bill_estimate(&self, org_id: u64, period: u32, as_of_ms: u64, amount_minor: u128, last_id: u64, binding_id: u64) -> Result<bool, PgErr> {
      self.0.one0(site::BILL_ESTIMATE, (U64(org_id), U32(period), U64(as_of_ms), U128(amount_minor), U64(last_id), U64(binding_id))).await.map_err(PgErr::Pg)
    }
    async fn bill_export(&self, arg: BillExportArg<'_>) -> Result<Option<BillExportRow>, PgErr> {
let BillExportArg {actor,org_id,project_id,ref_id,period,origin,engine,db_id,} = arg;
      let row = self.0.opt(site::BILL_EXPORT, (U64(actor), U64(org_id), U64(project_id), U64(ref_id), U32(period), U64(origin), engine, U64(db_id))).await.map_err(PgErr::Pg)?;
      Ok(row.map(|r| (r.get(0), r.get::<_, U64>(1).get(), r.get::<_, U128>(2).get(), r.get::<_, U64>(3).get(), r.get::<_, U128>(4).get())))
    }
    async fn bill_get(&self, period: u32, origin: u64, engine: &str, db_id: u64) -> Result<Option<BillGetRow>, PgErr> {
      let row = self.0.opt(site::BILL_GET, (U32(period), U64(origin), engine, U64(db_id))).await.map_err(PgErr::Pg)?;
      Ok(row.map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U64>(1).get(), r.get(2), r.get::<_, U64>(3).get(), r.get::<_, U128>(4).get(), r.get::<_, U64>(5).get(), r.get::<_, U128>(6).get(), r.get::<_, U64>(7).get(), r.get::<_, U64>(8).get())))
    }
    async fn bill_history(&self, actor: u64, org_id: u64, after: Option<BillHistoryCursor>, limit: u32) -> Result<Page<BillHistoryRow, BillHistoryCursor>, PgErr> {
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(PgErr::Limit("LIMIT exceeds max_limit"));
      }
      let fetch_lim = i64::from(limit) + 1;
      let mut raw_li = match after {
        None => self.0.li(site::BILL_HISTORY_FIRST, (U64(actor), U64(org_id), fetch_lim)).await.map_err(PgErr::Pg)?,
        Some(cur) => self.0.li(site::BILL_HISTORY_NEXT, (U64(actor), U64(org_id), fetch_lim, U32(cur))).await.map_err(PgErr::Pg)?,
      };
      let has_more = raw_li.len() > limit as usize;
      if has_more {
        raw_li.truncate(limit as usize);
      }
      let next = has_more.then(|| raw_li.last().map(|r| r.get::<_, U32>(0).get())).flatten();
      let row_li = raw_li.into_iter().map(|r| (r.get::<_, U32>(0).get(), r.get::<_, U64>(1).get(), r.get(2), r.get::<_, U8>(3).get(), r.get::<_, U128>(4).get(), r.get::<_, U64>(5).get(), r.get::<_, U128>(6).get(), r.get::<_, U64>(7).get(), r.get::<_, U128>(8).get())).collect();
      Ok(Page { row_li, next })
    }
    async fn bill_inventory(&self, org_id: u64, period: u32, after: Option<BillInventoryCursor>, limit: u32) -> Result<Page<BillInventoryRow, BillInventoryCursor>, PgErr> {
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(PgErr::Limit("LIMIT exceeds max_limit"));
      }
      let fetch_lim = i64::from(limit) + 1;
      let mut raw_li = match after {
        None => self.0.li(site::BILL_INVENTORY_FIRST, (U64(org_id), U32(period), fetch_lim)).await.map_err(PgErr::Pg)?,
        Some(cur) => self.0.li(site::BILL_INVENTORY_NEXT, (U64(org_id), U32(period), fetch_lim, U64(cur))).await.map_err(PgErr::Pg)?,
      };
      let has_more = raw_li.len() > limit as usize;
      if has_more {
        raw_li.truncate(limit as usize);
      }
      let next = has_more.then(|| raw_li.last().map(|r| r.get::<_, U64>(0).get())).flatten();
      let row_li = raw_li.into_iter().map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U64>(1).get(), r.get(2), r.get::<_, U64>(3).get(), r.get::<_, U32>(4).get(), r.get(5))).collect();
      Ok(Page { row_li, next })
    }
    async fn bill_loss_get(&self, actor: u64, org_id: u64, channel_id: u64, paid_code: &str) -> Result<Option<(u32,)>, PgErr> {
      let row = self.0.opt(site::BILL_LOSS_GET, (U64(actor), U64(org_id), U64(channel_id), paid_code)).await.map_err(PgErr::Pg)?;
      Ok(row.map(|r| (r.get::<_, U32>(0).get(),)))
    }
    async fn bill_loss_li(&self, actor: u64, org_id: u64, channel_id: u64) -> Result<Vec<BillLossLiRow>, PgErr> {
      let row_li = self.0.li(site::BILL_LOSS_LI, (U64(actor), U64(org_id), U64(channel_id))).await.map_err(PgErr::Pg)?;
      if row_li.len() > 1000 {
        return Err(PgErr::Limit("result exceeds max_limit"));
      }
      Ok(row_li.into_iter().map(|r| (r.get(0), r.get::<_, U8>(1).get(), r.get::<_, U32>(2).get())).collect())
    }
    async fn bill_loss_set(&self, actor: u64, org_id: u64, channel_id: u64, paid_code: &str, loss_ppm: u32) -> Result<Option<u64>, PgErr> {
      let val: Option<U64> = self.0.one0(site::BILL_LOSS_SET, (U64(actor), U64(org_id), U64(channel_id), paid_code, U32(loss_ppm))).await.map_err(PgErr::Pg)?;
      Ok(val.map(U64::get))
    }
    async fn bill_meter_page(&self, period: u32, org_id: u64, after: Option<BillMeterPageCursor>, limit: u32) -> Result<Page<BillMeterPageRow, BillMeterPageCursor>, PgErr> {
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(PgErr::Limit("LIMIT exceeds max_limit"));
      }
      let fetch_lim = i64::from(limit) + 1;
      let mut raw_li = match after {
        None => self.0.li(site::BILL_METER_PAGE_FIRST, (U32(period), U64(org_id), fetch_lim)).await.map_err(PgErr::Pg)?,
        Some(cur) => self.0.li(site::BILL_METER_PAGE_NEXT, (U32(period), U64(org_id), fetch_lim, U64(cur))).await.map_err(PgErr::Pg)?,
      };
      let has_more = raw_li.len() > limit as usize;
      if has_more {
        raw_li.truncate(limit as usize);
      }
      let next = has_more.then(|| raw_li.last().map(|r| r.get::<_, U64>(0).get())).flatten();
      let row_li = raw_li.into_iter().map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U64>(1).get(), r.get::<_, U64>(2).get(), r.get(3), r.get::<_, U64>(4).get(), r.get(5), r.get::<_, U64>(6).get(), r.get::<_, U128>(7).get(), r.get::<_, U64>(8).get(), r.get::<_, U128>(9).get(), r.get::<_, U64>(10).get(), r.get::<_, U8>(11).get(), r.get::<_, U64>(12).get())).collect();
      Ok(Page { row_li, next })
    }
    async fn bill_policy_get(&self, org_id: u64, period: u32) -> Result<Option<BillPolicyGetRow>, PgErr> {
      let row = self.0.opt(site::BILL_POLICY_GET, (U64(org_id), U32(period))).await.map_err(PgErr::Pg)?;
      Ok(row.map(|r| (r.get::<_, U64>(0).get(), r.get(1), r.get::<_, U8>(2).get(), r.get::<_, U128>(3).get(), r.get::<_, U64>(4).get(), r.get::<_, U64>(5).get(), r.get::<_, U64>(6).get(), r.get::<_, U8>(7).get(), r.get::<_, U64>(8).get())))
    }
    async fn bill_policy_limit(&self, actor: u64, org_id: u64, period: u32, limited: u8, cap_minor: u64) -> Result<bool, PgErr> {
      self.0.one0(site::BILL_POLICY_LIMIT, (U64(actor), U64(org_id), U32(period), U8(limited), U64(cap_minor))).await.map_err(PgErr::Pg)
    }
    async fn bill_policy_open(&self, arg: BillPolicyOpenArg<'_>) -> Result<Option<u64>, PgErr> {
let BillPolicyOpenArg {org_id,period,currency,free,free_cpu_us,free_byte,cpu_million_ms_minor,gb_month_minor,} = arg;
      let val: Option<U64> = self.0.one0(site::BILL_POLICY_OPEN, (U64(org_id), U32(period), currency, U8(free), U128(free_cpu_us), U64(free_byte), U64(cpu_million_ms_minor), U64(gb_month_minor))).await.map_err(PgErr::Pg)?;
      Ok(val.map(U64::get))
    }
    async fn bill_price_add(&self, org_id: u64, period: u32, policy_id: u64, product: &str, cpu_million_ms_minor: u64, gb_month_minor: u64) -> Result<Option<u64>, PgErr> {
      let val: Option<U64> = self.0.one0(site::BILL_PRICE_ADD, (U64(org_id), U32(period), U64(policy_id), product, U64(cpu_million_ms_minor), U64(gb_month_minor))).await.map_err(PgErr::Pg)?;
      Ok(val.map(U64::get))
    }
    async fn bill_price_get(&self, policy_id: u64, category: u8, product: &str) -> Result<Option<(u64, u64)>, PgErr> {
      let row = self.0.opt(site::BILL_PRICE_GET, (U64(policy_id), U8(category), product)).await.map_err(PgErr::Pg)?;
      Ok(row.map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U64>(1).get())))
    }
    async fn bill_receipt_add(&self, arg: BillReceiptAddArg<'_>) -> Result<Option<u64>, PgErr> {
let BillReceiptAddArg {org_id,paid_ms,book_code,book_atom,base_code,base_atom,paid_code,paid_minor,channel_id,loss_ppm,loss_minor,quote_ref,payment_ref,} = arg;
      let val: Option<U64> = self.0.one0(site::BILL_RECEIPT_ADD, (U64(org_id), U64(paid_ms), book_code, U128(book_atom), base_code, U128(base_atom), paid_code, U128(paid_minor), U64(channel_id), U32(loss_ppm), U128(loss_minor), quote_ref, payment_ref)).await.map_err(PgErr::Pg)?;
      Ok(val.map(U64::get))
    }
    async fn bill_receipt_li(&self, actor: u64, org_id: u64, before_id: u64) -> Result<Vec<BillReceiptLiRow>, PgErr> {
      let row_li = self.0.li(site::BILL_RECEIPT_LI, (U64(actor), U64(org_id), U64(before_id))).await.map_err(PgErr::Pg)?;
      Ok(row_li.into_iter().map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U64>(1).get(), r.get(2), r.get::<_, U128>(3).get(), r.get(4), r.get::<_, U128>(5).get(), r.get(6), r.get::<_, U128>(7).get(), r.get(8), r.get::<_, U64>(9).get(), r.get::<_, U32>(10).get(), r.get::<_, U128>(11).get())).collect())
    }
    async fn bill_record(&self, arg: BillRecordArg<'_>) -> Result<Option<u64>, PgErr> {
let BillRecordArg {period,project_id,origin,engine,db_id,org_id,label,as_of_ms,cpu_us,live_byte,byte_day,share_cnt,binding_id,} = arg;
      let val: Option<U64> = self.0.one0(site::BILL_RECORD, (U32(period), U64(project_id), U64(origin), engine, U64(db_id), U64(org_id), label, U64(as_of_ms), U128(cpu_us), U64(live_byte), U128(byte_day), U64(share_cnt), U64(binding_id))).await.map_err(PgErr::Pg)?;
      Ok(val.map(U64::get))
    }
    async fn bill_schedule(&self, arg: BillScheduleArg<'_>) -> Result<Option<u64>, PgErr> {
let BillScheduleArg {actor,org_id,project_id,origin,engine,db_id,ref_set,ref_id,period,binding_id,} = arg;
      let val: Option<U64> = self.0.one0(site::BILL_SCHEDULE, (U64(actor), U64(org_id), U64(project_id), U64(origin), engine, U64(db_id), U8(ref_set), U64(ref_id), U32(period), U64(binding_id))).await.map_err(PgErr::Pg)?;
      Ok(val.map(U64::get))
    }
    async fn bill_share_add(&self, arg: BillShareAddArg) -> Result<Option<u64>, PgErr> {
let BillShareAddArg {org_id,period,usage_id,as_of_ms,pos,user_id,cpu_us,live_byte,byte_day,} = arg;
      let val: Option<U64> = self.0.one0(site::BILL_SHARE_ADD, (U64(org_id), U32(period), U64(usage_id), U64(as_of_ms), U64(pos), U64(user_id), U128(cpu_us), U64(live_byte), U128(byte_day))).await.map_err(PgErr::Pg)?;
      Ok(val.map(U64::get))
    }
    async fn bill_share_page(&self, usage_id: u64, as_of_ms: u64, after: Option<BillSharePageCursor>, limit: u32) -> Result<Page<BillSharePageRow, BillSharePageCursor>, PgErr> {
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(PgErr::Limit("LIMIT exceeds max_limit"));
      }
      let fetch_lim = i64::from(limit) + 1;
      let mut raw_li = match after {
        None => self.0.li(site::BILL_SHARE_PAGE_FIRST, (U64(usage_id), U64(as_of_ms), fetch_lim)).await.map_err(PgErr::Pg)?,
        Some(cur) => self.0.li(site::BILL_SHARE_PAGE_NEXT, (U64(usage_id), U64(as_of_ms), fetch_lim, U64(cur))).await.map_err(PgErr::Pg)?,
      };
      let has_more = raw_li.len() > limit as usize;
      if has_more {
        raw_li.truncate(limit as usize);
      }
      let next = has_more.then(|| raw_li.last().map(|r| r.get::<_, U64>(0).get())).flatten();
      let row_li = raw_li.into_iter().map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U64>(1).get(), r.get::<_, U128>(2).get(), r.get::<_, U64>(3).get(), r.get::<_, U128>(4).get())).collect();
      Ok(Page { row_li, next })
    }
    async fn bill_spend(&self, actor: u64, period: u32, after: Option<BillSpendCursor>, limit: u32) -> Result<Page<BillSpendRow, BillSpendCursor>, PgErr> {
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(PgErr::Limit("LIMIT exceeds max_limit"));
      }
      let fetch_lim = i64::from(limit) + 1;
      let mut raw_li = match after {
        None => self.0.li(site::BILL_SPEND_FIRST, (U64(actor), U32(period), fetch_lim)).await.map_err(PgErr::Pg)?,
        Some(cur) => self.0.li(site::BILL_SPEND_NEXT, (U64(actor), U32(period), fetch_lim, U64(cur))).await.map_err(PgErr::Pg)?,
      };
      let has_more = raw_li.len() > limit as usize;
      if has_more {
        raw_li.truncate(limit as usize);
      }
      let next = has_more.then(|| raw_li.last().map(|r| r.get::<_, U64>(0).get())).flatten();
      let row_li = raw_li.into_iter().map(|r| (r.get::<_, U64>(0).get(), r.get(1), r.get(2), r.get::<_, U8>(3).get(), r.get::<_, U64>(4).get(), r.get::<_, U128>(5).get(), r.get::<_, U64>(6).get(), r.get::<_, U128>(7).get())).collect();
      Ok(Page { row_li, next })
    }
    async fn bill_statement(&self, actor: u64, org_id: u64, period: u32) -> Result<Option<BillStatementRow>, PgErr> {
      let row = self.0.opt(site::BILL_STATEMENT, (U64(actor), U64(org_id), U32(period))).await.map_err(PgErr::Pg)?;
      Ok(row.map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U64>(1).get(), r.get::<_, U64>(2).get(), r.get::<_, U128>(3).get(), r.get::<_, U64>(4).get(), r.get::<_, U128>(5).get(), r.get::<_, U128>(6).get(), r.get(7))))
    }
    async fn bill_tail(&self, org_id: u64, period: u32) -> Result<Option<u64>, PgErr> {
      let val: Option<U64> = self.0.one0(site::BILL_TAIL, (U64(org_id), U32(period))).await.map_err(PgErr::Pg)?;
      Ok(val.map(U64::get))
    }
  }

  impl<C: Executor> BillChannelRaw for PgRaw<C> {
    async fn bill_channel_add(&self, merchant_ref: &str, label: &str) -> Result<Option<u64>, PgErr> {
      let val: Option<U64> = self.0.one0(site::BILL_CHANNEL_ADD, (merchant_ref, label)).await.map_err(PgErr::Pg)?;
      Ok(val.map(U64::get))
    }
    async fn bill_channel_currency_set(&self, channel_id: u64, paid_code: &str, enabled: u8) -> Result<Option<u64>, PgErr> {
      let val: Option<U64> = self.0.one0(site::BILL_CHANNEL_CURRENCY_SET, (U64(channel_id), paid_code, U8(enabled))).await.map_err(PgErr::Pg)?;
      Ok(val.map(U64::get))
    }
    async fn bill_channel_get(&self, id: u64) -> Result<Option<(String, u8)>, PgErr> {
      let row = self.0.opt(site::BILL_CHANNEL_GET, (U64(id),)).await.map_err(PgErr::Pg)?;
      Ok(row.map(|r| (r.get(0), r.get::<_, U8>(1).get())))
    }
    async fn bill_channel_li(&self, after: Option<BillChannelLiCursor>, limit: u32) -> Result<Page<BillChannelLiRow, BillChannelLiCursor>, PgErr> {
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(PgErr::Limit("LIMIT exceeds max_limit"));
      }
      let fetch_lim = i64::from(limit) + 1;
      let mut raw_li = match after {
        None => self.0.li(site::BILL_CHANNEL_LI_FIRST, (fetch_lim,)).await.map_err(PgErr::Pg)?,
        Some(cur) => self.0.li(site::BILL_CHANNEL_LI_NEXT, (fetch_lim, U64(cur))).await.map_err(PgErr::Pg)?,
      };
      let has_more = raw_li.len() > limit as usize;
      if has_more {
        raw_li.truncate(limit as usize);
      }
      let next = has_more.then(|| raw_li.last().map(|r| r.get::<_, U64>(0).get())).flatten();
      let row_li = raw_li.into_iter().map(|r| (r.get::<_, U64>(0).get(), r.get(1), r.get::<_, U8>(2).get())).collect();
      Ok(Page { row_li, next })
    }
    async fn bill_channel_set(&self, id: u64, label: &str, enabled: u8) -> Result<bool, PgErr> {
      self.0.one0(site::BILL_CHANNEL_SET, (U64(id), label, U8(enabled))).await.map_err(PgErr::Pg)
    }
  }

  impl<C: Executor> BillMethodRaw for PgRaw<C> {
    async fn bill_method_add(&self, actor: u64, channel_id: u64, vault_ref: &str, label: &str) -> Result<Option<u64>, PgErr> {
      let val: Option<U64> = self.0.one0(site::BILL_METHOD_ADD, (U64(actor), U64(channel_id), vault_ref, label)).await.map_err(PgErr::Pg)?;
      Ok(val.map(U64::get))
    }
    async fn bill_method_approve(&self, actor: u64, org_id: u64, id: u64, priority: u32) -> Result<bool, PgErr> {
      self.0.one0(site::BILL_METHOD_APPROVE, (U64(actor), U64(org_id), U64(id), U32(priority))).await.map_err(PgErr::Pg)
    }
    async fn bill_method_check(&self, org_id: u64, id: u64, currency: &str, amount_minor: u64) -> Result<Option<BillMethodCheckRow>, PgErr> {
      let row = self.0.opt(site::BILL_METHOD_CHECK, (U64(org_id), U64(id), currency, U64(amount_minor))).await.map_err(PgErr::Pg)?;
      Ok(row.map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U64>(1).get(), r.get(2))))
    }
    async fn bill_method_detach(&self, actor: u64, method_id: u64) -> Result<bool, PgErr> {
      self.0.one0(site::BILL_METHOD_DETACH, (U64(actor), U64(method_id))).await.map_err(PgErr::Pg)
    }
    async fn bill_method_li(&self, actor: u64, after: Option<BillMethodLiCursor>, limit: u32) -> Result<Page<BillMethodLiRow, BillMethodLiCursor>, PgErr> {
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(PgErr::Limit("LIMIT exceeds max_limit"));
      }
      let fetch_lim = i64::from(limit) + 1;
      let mut raw_li = match after {
        None => self.0.li(site::BILL_METHOD_LI_FIRST, (U64(actor), fetch_lim)).await.map_err(PgErr::Pg)?,
        Some(cur) => self.0.li(site::BILL_METHOD_LI_NEXT, (U64(actor), fetch_lim, U64(cur))).await.map_err(PgErr::Pg)?,
      };
      let has_more = raw_li.len() > limit as usize;
      if has_more {
        raw_li.truncate(limit as usize);
      }
      let next = has_more.then(|| raw_li.last().map(|r| r.get::<_, U64>(0).get())).flatten();
      let row_li = raw_li.into_iter().map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U64>(1).get(), r.get(2), r.get::<_, U8>(3).get())).collect();
      Ok(Page { row_li, next })
    }
    async fn bill_method_linked(&self, actor: u64, method_id: u64, after: Option<BillMethodLinkedCursor>, limit: u32) -> Result<Page<BillMethodLinkedRow, BillMethodLinkedCursor>, PgErr> {
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(PgErr::Limit("LIMIT exceeds max_limit"));
      }
      let fetch_lim = i64::from(limit) + 1;
      let mut raw_li = match after {
        None => self.0.li(site::BILL_METHOD_LINKED_FIRST, (U64(actor), U64(method_id), fetch_lim)).await.map_err(PgErr::Pg)?,
        Some(cur) => self.0.li(site::BILL_METHOD_LINKED_NEXT, (U64(actor), U64(method_id), fetch_lim, U64(cur))).await.map_err(PgErr::Pg)?,
      };
      let has_more = raw_li.len() > limit as usize;
      if has_more {
        raw_li.truncate(limit as usize);
      }
      let next = has_more.then(|| raw_li.last().map(|r| r.get::<_, U64>(0).get())).flatten();
      let row_li = raw_li.into_iter().map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U64>(1).get(), r.get::<_, U64>(2).get(), r.get::<_, U32>(3).get(), r.get(4), r.get::<_, U64>(5).get())).collect();
      Ok(Page { row_li, next })
    }
    async fn bill_method_offer(&self, actor: u64, org_id: u64, method_id: u64, member_id: u64, currency: &str, cap_minor: u64) -> Result<Option<u64>, PgErr> {
      let val: Option<U64> = self.0.one0(site::BILL_METHOD_OFFER, (U64(actor), U64(org_id), U64(method_id), U64(member_id), currency, U64(cap_minor))).await.map_err(PgErr::Pg)?;
      Ok(val.map(U64::get))
    }
    async fn bill_method_queue(&self, actor: u64, org_id: u64, after: Option<BillMethodQueueCursor>, limit: u32) -> Result<Page<BillMethodQueueRow, BillMethodQueueCursor>, PgErr> {
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(PgErr::Limit("LIMIT exceeds max_limit"));
      }
      let fetch_lim = i64::from(limit) + 1;
      let mut raw_li = match after {
        None => self.0.li(site::BILL_METHOD_QUEUE_FIRST, (U64(actor), U64(org_id), fetch_lim)).await.map_err(PgErr::Pg)?,
        Some(cur) => self.0.li(site::BILL_METHOD_QUEUE_NEXT, (U64(actor), U64(org_id), fetch_lim, U32(cur.0), U64(cur.1))).await.map_err(PgErr::Pg)?,
      };
      let has_more = raw_li.len() > limit as usize;
      if has_more {
        raw_li.truncate(limit as usize);
      }
      let next = has_more.then(|| raw_li.last().map(|r| (r.get::<_, U32>(0).get(), r.get::<_, U64>(1).get()))).flatten();
      let row_li = raw_li.into_iter().map(|r| (r.get::<_, U32>(0).get(), r.get::<_, U64>(1).get(), r.get::<_, U64>(2).get(), r.get::<_, U64>(3).get(), r.get::<_, U64>(4).get(), r.get(5), r.get::<_, U64>(6).get(), r.get(7))).collect();
      Ok(Page { row_li, next })
    }
    async fn bill_method_revoke(&self, actor: u64, org_id: u64, id: u64) -> Result<bool, PgErr> {
      self.0.one0(site::BILL_METHOD_REVOKE, (U64(actor), U64(org_id), U64(id))).await.map_err(PgErr::Pg)
    }
  }

  impl<C: Executor> FxRaw for PgRaw<C> {
    async fn fx_add(&self, arg: FxAddArg<'_>) -> Result<Option<u64>, PgErr> {
let FxAddArg {base_id,quote_id,window_ms,valid_ms,expires_ms,rate_e12,source_ref,} = arg;
      let val: Option<U64> = self.0.one0(site::FX_ADD, (U64(base_id), U64(quote_id), U64(window_ms), U64(valid_ms), U64(expires_ms), U128(rate_e12), source_ref)).await.map_err(PgErr::Pg)?;
      Ok(val.map(U64::get))
    }
    async fn fx_at(&self, base_id: u64, quote_id: u64, now_ms: u64) -> Result<Option<FxAtRow>, PgErr> {
      let row = self.0.opt(site::FX_AT, (U64(base_id), U64(quote_id), U64(now_ms))).await.map_err(PgErr::Pg)?;
      Ok(row.map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U128>(1).get(), r.get::<_, U64>(2).get(), r.get(3))))
    }
    async fn fx_currency_disable(&self, id: u64) -> Result<bool, PgErr> {
      self.0.one0(site::FX_CURRENCY_DISABLE, (U64(id),)).await.map_err(PgErr::Pg)
    }
    async fn fx_currency_enable(&self, id: u64) -> Result<bool, PgErr> {
      self.0.one0(site::FX_CURRENCY_ENABLE, (U64(id),)).await.map_err(PgErr::Pg)
    }
    async fn fx_currency_get(&self, code: &str) -> Result<Option<FxCurrencyGetRow>, PgErr> {
      let row = self.0.opt(site::FX_CURRENCY_GET, (code,)).await.map_err(PgErr::Pg)?;
      Ok(row.map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U8>(1).get(), r.get::<_, U8>(2).get())))
    }
    async fn fx_currency_li(&self) -> Result<Vec<FxCurrencyLiRow>, PgErr> {
      let row_li = self.0.li(site::FX_CURRENCY_LI, ()).await.map_err(PgErr::Pg)?;
      if row_li.len() > 1000 {
        return Err(PgErr::Limit("result exceeds max_limit"));
      }
      Ok(row_li.into_iter().map(|r| (r.get::<_, U64>(0).get(), r.get(1), r.get::<_, U8>(2).get(), r.get::<_, U8>(3).get())).collect())
    }
    async fn fx_currency_seed(&self) -> Result<(), PgErr> {
      let _ = self.0.exec(site::FX_CURRENCY_SEED, ()).await.map_err(PgErr::Pg)?;
      Ok(())
    }
    async fn fx_get(&self, id: u64) -> Result<Option<FxGetRow>, PgErr> {
      let row = self.0.opt(site::FX_GET, (U64(id),)).await.map_err(PgErr::Pg)?;
      Ok(row.map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U64>(1).get(), r.get::<_, U64>(2).get(), r.get::<_, U64>(3).get(), r.get::<_, U128>(4).get(), r.get(5))))
    }
    async fn fx_history(&self, base_id: u64, quote_id: u64, before_ms: u64) -> Result<Vec<FxHistoryRow>, PgErr> {
      let row_li = self.0.li(site::FX_HISTORY, (U64(base_id), U64(quote_id), U64(before_ms))).await.map_err(PgErr::Pg)?;
      Ok(row_li.into_iter().map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U64>(1).get(), r.get::<_, U64>(2).get(), r.get::<_, U128>(3).get(), r.get(4))).collect())
    }
  }

  impl<C: Executor> IamAdminRaw for PgRaw<C> {
    async fn iam_admin_li(&self) -> Result<Vec<IamAdminLiRow>, PgErr> {
      let row_li = self.0.li(site::IAM_ADMIN_LI, ()).await.map_err(PgErr::Pg)?;
      if row_li.len() > 1000 {
        return Err(PgErr::Limit("result exceeds max_limit"));
      }
      Ok(row_li.into_iter().map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U64>(1).get(), r.get::<_, U64>(2).get(), r.get::<_, U8>(3).get())).collect())
    }
    async fn iam_admin_rm(&self, uid: u64) -> Result<bool, PgErr> {
      self.0.one0(site::IAM_ADMIN_RM, (U64(uid),)).await.map_err(PgErr::Pg)
    }
    async fn iam_admin_role(&self, uid: u64) -> Result<Option<u8>, PgErr> {
      let val: Option<U8> = self.0.one0(site::IAM_ADMIN_ROLE, (U64(uid),)).await.map_err(PgErr::Pg)?;
      Ok(val.map(U8::get))
    }
    async fn iam_admin_set(&self, uid: u64, op_id: u64, role: u8) -> Result<(), PgErr> {
      let _ = self.0.exec(site::IAM_ADMIN_SET, (U64(uid), U64(op_id), U8(role))).await.map_err(PgErr::Pg)?;
      Ok(())
    }
  }

  impl<C: Executor> IamAgentRaw for PgRaw<C> {
    async fn iam_agent_get(&self, id: u64) -> Result<Option<String>, PgErr> {
      self.0.one0(site::IAM_AGENT_GET, (U64(id),)).await.map_err(PgErr::Pg)
    }
    async fn iam_agent_id_by_hash(&self, hash: u128) -> Result<Option<u64>, PgErr> {
      let val: Option<U64> = self.0.one0(site::IAM_AGENT_ID_BY_HASH, (U128(hash),)).await.map_err(PgErr::Pg)?;
      Ok(val.map(U64::get))
    }
    async fn iam_agent_intern(&self, hash: u128, val: &str) -> Result<u64, PgErr> {
      let val: U64 = self.0.one0(site::IAM_AGENT_INTERN, (U128(hash), val)).await.map_err(PgErr::Pg)?;
      Ok(val.get())
    }
  }

  impl<C: Executor> IamDeviceRaw for PgRaw<C> {
    async fn iam_device_add(&self, agent_id: u64, token: &[u8]) -> Result<u64, PgErr> {
      let val: U64 = self.0.one0(site::IAM_DEVICE_ADD, (U64(agent_id), token)).await.map_err(PgErr::Pg)?;
      Ok(val.get())
    }
    async fn iam_device_by_token(&self, token: &[u8]) -> Result<Option<(u64, u64)>, PgErr> {
      let row = self.0.opt(site::IAM_DEVICE_BY_TOKEN, (token,)).await.map_err(PgErr::Pg)?;
      Ok(row.map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U64>(1).get())))
    }
    async fn iam_device_rm(&self, device_id: u64) -> Result<bool, PgErr> {
      self.0.one0(site::IAM_DEVICE_RM, (U64(device_id),)).await.map_err(PgErr::Pg)
    }
    async fn iam_device_set_agent(&self, device_id: u64, agent_id: u64) -> Result<bool, PgErr> {
      self.0.one0(site::IAM_DEVICE_SET_AGENT, (U64(device_id), U64(agent_id))).await.map_err(PgErr::Pg)
    }
  }

  impl<C: Executor> IamMailRaw for PgRaw<C> {
    async fn iam_mail_bind(&self, uid: u64, host: &str, prefix: &str) -> Result<Option<u64>, PgErr> {
      let val: Option<U64> = self.0.one0(site::IAM_MAIL_BIND, (U64(uid), host, prefix)).await.map_err(PgErr::Pg)?;
      Ok(val.map(U64::get))
    }
    async fn iam_mail_intern(&self, host: &str, prefix: &str) -> Result<u64, PgErr> {
      let val: U64 = self.0.one0(site::IAM_MAIL_INTERN, (host, prefix)).await.map_err(PgErr::Pg)?;
      Ok(val.get())
    }
    async fn iam_mail_li(&self, uid: u64) -> Result<Vec<IamMailLiRow>, PgErr> {
      let row_li = self.0.li(site::IAM_MAIL_LI, (U64(uid),)).await.map_err(PgErr::Pg)?;
      if row_li.len() > 1000 {
        return Err(PgErr::Limit("result exceeds max_limit"));
      }
      Ok(row_li.into_iter().map(|r| (r.get::<_, U64>(0).get(), r.get(1), r.get::<_, U64>(2).get())).collect())
    }
    async fn iam_mail_primary(&self, uid: u64) -> Result<Option<IamMailPrimaryRow>, PgErr> {
      let row = self.0.opt(site::IAM_MAIL_PRIMARY, (U64(uid),)).await.map_err(PgErr::Pg)?;
      Ok(row.map(|r| (r.get::<_, U64>(0).get(), r.get(1), r.get::<_, U64>(2).get())))
    }
    async fn iam_mail_set_primary(&self, uid: u64, mail_id: u64) -> Result<bool, PgErr> {
      self.0.one0(site::IAM_MAIL_SET_PRIMARY, (U64(uid), U64(mail_id))).await.map_err(PgErr::Pg)
    }
    async fn iam_mail_uid_by_addr(&self, host: &str, prefix: &str) -> Result<Option<u64>, PgErr> {
      let val: Option<U64> = self.0.one0(site::IAM_MAIL_UID_BY_ADDR, (host, prefix)).await.map_err(PgErr::Pg)?;
      Ok(val.map(U64::get))
    }
    async fn iam_mail_unbind(&self, uid: u64, host: &str, prefix: &str) -> Result<bool, PgErr> {
      self.0.one0(site::IAM_MAIL_UNBIND, (U64(uid), host, prefix)).await.map_err(PgErr::Pg)
    }
  }

  impl<C: Executor> IamSignedRaw for PgRaw<C> {
    async fn iam_signed_cur_uid(&self, device_id: u64) -> Result<Option<u64>, PgErr> {
      let val: Option<U64> = self.0.one0(site::IAM_SIGNED_CUR_UID, (U64(device_id),)).await.map_err(PgErr::Pg)?;
      Ok(val.map(U64::get))
    }
    async fn iam_signed_device_li(&self, uid: u64) -> Result<Vec<(u64, u64)>, PgErr> {
      let row_li = self.0.li(site::IAM_SIGNED_DEVICE_LI, (U64(uid),)).await.map_err(PgErr::Pg)?;
      if row_li.len() > 1000 {
        return Err(PgErr::Limit("result exceeds max_limit"));
      }
      Ok(row_li.into_iter().map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U64>(1).get())).collect())
    }
    async fn iam_signed_history_uid_li(&self, device_id: u64) -> Result<Vec<u64>, PgErr> {
      let row_li = self.0.li(site::IAM_SIGNED_HISTORY_UID_LI, (U64(device_id),)).await.map_err(PgErr::Pg)?;
      if row_li.len() > 4096 {
        return Err(PgErr::Limit("result exceeds max_limit"));
      }
      Ok(row_li.into_iter().map(|r| r.get::<_, U64>(0).get()).collect())
    }
    async fn iam_signed_sign_in(&self, device_id: u64, uid: u64) -> Result<u64, PgErr> {
      let val: U64 = self.0.one0(site::IAM_SIGNED_SIGN_IN, (U64(device_id), U64(uid))).await.map_err(PgErr::Pg)?;
      Ok(val.get())
    }
    async fn iam_signed_sign_out(&self, device_id: u64, uid: u64) -> Result<bool, PgErr> {
      self.0.one0(site::IAM_SIGNED_SIGN_OUT, (U64(device_id), U64(uid))).await.map_err(PgErr::Pg)
    }
    async fn iam_signed_sign_out_device(&self, device_id: u64) -> Result<u64, PgErr> {
      let val: U64 = self.0.one0(site::IAM_SIGNED_SIGN_OUT_DEVICE, (U64(device_id),)).await.map_err(PgErr::Pg)?;
      Ok(val.get())
    }
    async fn iam_signed_sign_out_uid(&self, uid: u64) -> Result<u64, PgErr> {
      let val: U64 = self.0.one0(site::IAM_SIGNED_SIGN_OUT_UID, (U64(uid),)).await.map_err(PgErr::Pg)?;
      Ok(val.get())
    }
    async fn iam_signed_uid_li(&self, device_id: u64) -> Result<Vec<(u64, u64)>, PgErr> {
      let row_li = self.0.li(site::IAM_SIGNED_UID_LI, (U64(device_id),)).await.map_err(PgErr::Pg)?;
      if row_li.len() > 4096 {
        return Err(PgErr::Limit("result exceeds max_limit"));
      }
      Ok(row_li.into_iter().map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U64>(1).get())).collect())
    }
  }

  impl<C: Executor> IamUidRaw for PgRaw<C> {
    async fn iam_uid_add(&self, name: &str) -> Result<u64, PgErr> {
      let val: U64 = self.0.one0(site::IAM_UID_ADD, (name,)).await.map_err(PgErr::Pg)?;
      Ok(val.get())
    }
    async fn iam_uid_get(&self, uid: u64) -> Result<Option<(u64, String)>, PgErr> {
      let row = self.0.opt(site::IAM_UID_GET, (U64(uid),)).await.map_err(PgErr::Pg)?;
      Ok(row.map(|r| (r.get::<_, U64>(0).get(), r.get(1))))
    }
    async fn iam_uid_rename(&self, uid: u64, name: &str) -> Result<bool, PgErr> {
      self.0.one0(site::IAM_UID_RENAME, (U64(uid), name)).await.map_err(PgErr::Pg)
    }
  }

  impl<C: Executor> MigRaw for PgRaw<C> {
    async fn mig_latest(&self, scope: u8) -> Result<Option<u32>, PgErr> {
      let val: Option<U32> = self.0.one0(site::MIG_LATEST, (U8(scope),)).await.map_err(PgErr::Pg)?;
      Ok(val.map(U32::get))
    }
    async fn mig_record(&self, scope: u8, ver: u32) -> Result<(), PgErr> {
      let _ = self.0.exec(site::MIG_RECORD, (U8(scope), U32(ver))).await.map_err(PgErr::Pg)?;
      Ok(())
    }
  }

  impl<C: Executor> OrgRaw for PgRaw<C> {
    async fn org_joined(&self, uid: u64, after: Option<OrgJoinedCursor>, limit: u32) -> Result<Page<(u64,), OrgJoinedCursor>, PgErr> {
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(PgErr::Limit("LIMIT exceeds max_limit"));
      }
      let fetch_lim = i64::from(limit) + 1;
      let mut raw_li = match after {
        None => self.0.li(site::ORG_JOINED_FIRST, (U64(uid), fetch_lim)).await.map_err(PgErr::Pg)?,
        Some(cur) => self.0.li(site::ORG_JOINED_NEXT, (U64(uid), fetch_lim, U64(cur))).await.map_err(PgErr::Pg)?,
      };
      let has_more = raw_li.len() > limit as usize;
      if has_more {
        raw_li.truncate(limit as usize);
      }
      let next = has_more.then(|| raw_li.last().map(|r| r.get::<_, U64>(0).get())).flatten();
      let row_li = raw_li.into_iter().map(|r| (r.get::<_, U64>(0).get(),)).collect();
      Ok(Page { row_li, next })
    }
    async fn org_owned(&self, uid: u64, after: Option<OrgOwnedCursor>, limit: u32) -> Result<Page<(u64, String), OrgOwnedCursor>, PgErr> {
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(PgErr::Limit("LIMIT exceeds max_limit"));
      }
      let fetch_lim = i64::from(limit) + 1;
      let mut raw_li = match after {
        None => self.0.li(site::ORG_OWNED_FIRST, (U64(uid), fetch_lim)).await.map_err(PgErr::Pg)?,
        Some(cur) => self.0.li(site::ORG_OWNED_NEXT, (U64(uid), fetch_lim, U64(cur))).await.map_err(PgErr::Pg)?,
      };
      let has_more = raw_li.len() > limit as usize;
      if has_more {
        raw_li.truncate(limit as usize);
      }
      let next = has_more.then(|| raw_li.last().map(|r| r.get::<_, U64>(0).get())).flatten();
      let row_li = raw_li.into_iter().map(|r| (r.get::<_, U64>(0).get(), r.get(1))).collect();
      Ok(Page { row_li, next })
    }
  }

  impl<C: Executor> OrgProjectRaw for PgRaw<C> {
    async fn org_project_bind(&self, arg: OrgProjectBindArg<'_>) -> Result<Option<u64>, PgErr> {
let OrgProjectBindArg {actor,org_id,project_id,origin,engine,db_id,ref_set,ref_id,} = arg;
      let val: Option<U64> = self.0.one0(site::ORG_PROJECT_BIND, (U64(actor), U64(org_id), U64(project_id), U64(origin), engine, U64(db_id), U8(ref_set), U64(ref_id))).await.map_err(PgErr::Pg)?;
      Ok(val.map(U64::get))
    }
    async fn org_project_cap(&self, project_id: u64) -> Result<Option<u64>, PgErr> {
      let val: Option<U64> = self.0.one0(site::ORG_PROJECT_CAP, (U64(project_id),)).await.map_err(PgErr::Pg)?;
      Ok(val.map(U64::get))
    }
    async fn org_project_claim(&self, actor: u64, org_id: u64, project_id: u64, ticket_id: u64, previous: u64, member_id: u64) -> Result<bool, PgErr> {
      self.0.one0(site::ORG_PROJECT_CLAIM, (U64(actor), U64(org_id), U64(project_id), U64(ticket_id), U64(previous), U64(member_id))).await.map_err(PgErr::Pg)
    }
    async fn org_project_clear_cap(&self, actor: u64, project_id: u64) -> Result<bool, PgErr> {
      self.0.one0(site::ORG_PROJECT_CLEAR_CAP, (U64(actor), U64(project_id))).await.map_err(PgErr::Pg)
    }
    async fn org_project_db_li(&self, project_id: u64, after: Option<OrgProjectDbLiCursor>, limit: u32) -> Result<Page<OrgProjectDbLiRow, OrgProjectDbLiCursor>, PgErr> {
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(PgErr::Limit("LIMIT exceeds max_limit"));
      }
      let fetch_lim = i64::from(limit) + 1;
      let mut raw_li = match after {
        None => self.0.li(site::ORG_PROJECT_DB_LI_FIRST, (U64(project_id), fetch_lim)).await.map_err(PgErr::Pg)?,
        Some(cur) => self.0.li(site::ORG_PROJECT_DB_LI_NEXT, (U64(project_id), fetch_lim, U64(cur))).await.map_err(PgErr::Pg)?,
      };
      let has_more = raw_li.len() > limit as usize;
      if has_more {
        raw_li.truncate(limit as usize);
      }
      let next = has_more.then(|| raw_li.last().map(|r| r.get::<_, U64>(0).get())).flatten();
      let row_li = raw_li.into_iter().map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U64>(1).get(), r.get(2), r.get::<_, U64>(3).get())).collect();
      Ok(Page { row_li, next })
    }
    async fn org_project_ensure(&self, org_id: u64, uid: u64, name: &str) -> Result<Option<u64>, PgErr> {
      let val: Option<U64> = self.0.one0(site::ORG_PROJECT_ENSURE, (U64(org_id), U64(uid), name)).await.map_err(PgErr::Pg)?;
      Ok(val.map(U64::get))
    }
    async fn org_project_finish(&self, arg: OrgProjectFinishArg<'_>) -> Result<Option<u64>, PgErr> {
let OrgProjectFinishArg {actor,org_id,project_id,member_id,ticket_id,origin,engine,db_id,ref_set,ref_id,first_period,from_s,until_s,} = arg;
      let val: Option<U64> = self.0.one0(site::ORG_PROJECT_FINISH, (U64(actor), U64(org_id), U64(project_id), U64(member_id), U64(ticket_id), U64(origin), engine, U64(db_id), U8(ref_set), U64(ref_id), U32(first_period), U64(from_s), U64(until_s))).await.map_err(PgErr::Pg)?;
      Ok(val.map(U64::get))
    }
    async fn org_project_get(&self, project_id: u64) -> Result<Option<OrgProjectGetRow>, PgErr> {
      let row = self.0.opt(site::ORG_PROJECT_GET, (U64(project_id),)).await.map_err(PgErr::Pg)?;
      Ok(row.map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U64>(1).get(), r.get(2))))
    }
    async fn org_project_granted(&self, member_id: u64, after: Option<OrgProjectGrantedCursor>, limit: u32) -> Result<Page<(u64, u8), OrgProjectGrantedCursor>, PgErr> {
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(PgErr::Limit("LIMIT exceeds max_limit"));
      }
      let fetch_lim = i64::from(limit) + 1;
      let mut raw_li = match after {
        None => self.0.li(site::ORG_PROJECT_GRANTED_FIRST, (U64(member_id), fetch_lim)).await.map_err(PgErr::Pg)?,
        Some(cur) => self.0.li(site::ORG_PROJECT_GRANTED_NEXT, (U64(member_id), fetch_lim, U64(cur))).await.map_err(PgErr::Pg)?,
      };
      let has_more = raw_li.len() > limit as usize;
      if has_more {
        raw_li.truncate(limit as usize);
      }
      let next = has_more.then(|| raw_li.last().map(|r| r.get::<_, U64>(0).get())).flatten();
      let row_li = raw_li.into_iter().map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U8>(1).get())).collect();
      Ok(Page { row_li, next })
    }
    async fn org_project_join_org(&self, actor: u64, org_id: u64, uid: u64, role: u8) -> Result<Option<u64>, PgErr> {
      let val: Option<U64> = self.0.one0(site::ORG_PROJECT_JOIN_ORG, (U64(actor), U64(org_id), U64(uid), U8(role))).await.map_err(PgErr::Pg)?;
      Ok(val.map(U64::get))
    }
    async fn org_project_leave_org(&self, actor: u64, org_id: u64, uid: u64) -> Result<bool, PgErr> {
      self.0.one0(site::ORG_PROJECT_LEAVE_ORG, (U64(actor), U64(org_id), U64(uid))).await.map_err(PgErr::Pg)
    }
    async fn org_project_li(&self, org_id: u64, after: Option<OrgProjectLiCursor>, limit: u32) -> Result<Page<(u64, String), OrgProjectLiCursor>, PgErr> {
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(PgErr::Limit("LIMIT exceeds max_limit"));
      }
      let fetch_lim = i64::from(limit) + 1;
      let mut raw_li = match after {
        None => self.0.li(site::ORG_PROJECT_LI_FIRST, (U64(org_id), fetch_lim)).await.map_err(PgErr::Pg)?,
        Some(cur) => self.0.li(site::ORG_PROJECT_LI_NEXT, (U64(org_id), fetch_lim, U64(cur))).await.map_err(PgErr::Pg)?,
      };
      let has_more = raw_li.len() > limit as usize;
      if has_more {
        raw_li.truncate(limit as usize);
      }
      let next = has_more.then(|| raw_li.last().map(|r| r.get::<_, U64>(0).get())).flatten();
      let row_li = raw_li.into_iter().map(|r| (r.get::<_, U64>(0).get(), r.get(1))).collect();
      Ok(Page { row_li, next })
    }
    async fn org_project_member(&self, org_id: u64, uid: u64) -> Result<Option<(u64, u8)>, PgErr> {
      let row = self.0.opt(site::ORG_PROJECT_MEMBER, (U64(org_id), U64(uid))).await.map_err(PgErr::Pg)?;
      Ok(row.map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U8>(1).get())))
    }
    async fn org_project_open(&self, app: &str, customer: &str, uid: u64, name: &str) -> Result<Option<(u64, u64)>, PgErr> {
      let row = self.0.opt(site::ORG_PROJECT_OPEN, (app, customer, U64(uid), name)).await.map_err(PgErr::Pg)?;
      Ok(row.map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U64>(1).get())))
    }
    async fn org_project_org(&self, org_id: u64) -> Result<Option<(u64, String)>, PgErr> {
      let row = self.0.opt(site::ORG_PROJECT_ORG, (U64(org_id),)).await.map_err(PgErr::Pg)?;
      Ok(row.map(|r| (r.get::<_, U64>(0).get(), r.get(1))))
    }
    async fn org_project_pending(&self, actor: u64, org_id: u64, project_id: u64, after: Option<OrgProjectPendingCursor>, limit: u32) -> Result<Page<OrgProjectPendingRow, OrgProjectPendingCursor>, PgErr> {
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(PgErr::Limit("LIMIT exceeds max_limit"));
      }
      let fetch_lim = i64::from(limit) + 1;
      let mut raw_li = match after {
        None => self.0.li(site::ORG_PROJECT_PENDING_FIRST, (U64(actor), U64(org_id), U64(project_id), fetch_lim)).await.map_err(PgErr::Pg)?,
        Some(cur) => self.0.li(site::ORG_PROJECT_PENDING_NEXT, (U64(actor), U64(org_id), U64(project_id), fetch_lim, U64(cur))).await.map_err(PgErr::Pg)?,
      };
      let has_more = raw_li.len() > limit as usize;
      if has_more {
        raw_li.truncate(limit as usize);
      }
      let next = has_more.then(|| raw_li.last().map(|r| r.get::<_, U64>(0).get())).flatten();
      let row_li = raw_li.into_iter().map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U64>(1).get(), r.get::<_, U64>(2).get(), r.get::<_, U64>(3).get(), r.get(4), r.get(5), r.get::<_, U8>(6).get(), r.get::<_, U64>(7).get())).collect();
      Ok(Page { row_li, next })
    }
    async fn org_project_request(&self, arg: OrgProjectRequestArg<'_>) -> Result<Option<u64>, PgErr> {
let OrgProjectRequestArg {actor,org_id,project_id,member_id,request_id,origin,engine,name,ref_set,ref_id,} = arg;
      let val: Option<U64> = self.0.one0(site::ORG_PROJECT_REQUEST, (U64(actor), U64(org_id), U64(project_id), U64(member_id), U64(request_id), U64(origin), engine, name, U8(ref_set), U64(ref_id))).await.map_err(PgErr::Pg)?;
      Ok(val.map(U64::get))
    }
    async fn org_project_resolve(&self, origin: u64, engine: &str, db_id: u64) -> Result<Option<(u64, u64)>, PgErr> {
      let row = self.0.opt(site::ORG_PROJECT_RESOLVE, (U64(origin), engine, U64(db_id))).await.map_err(PgErr::Pg)?;
      Ok(row.map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U64>(1).get())))
    }
    async fn org_project_revoke(&self, actor: u64, uid: u64, org_id: u64, project_id: u64, member_id: u64) -> Result<bool, PgErr> {
      self.0.one0(site::ORG_PROJECT_REVOKE, (U64(actor), U64(uid), U64(org_id), U64(project_id), U64(member_id))).await.map_err(PgErr::Pg)
    }
    async fn org_project_role(&self, project_id: u64, member_id: u64) -> Result<Option<u8>, PgErr> {
      let val: Option<U8> = self.0.one0(site::ORG_PROJECT_ROLE, (U64(project_id), U64(member_id))).await.map_err(PgErr::Pg)?;
      Ok(val.map(U8::get))
    }
    async fn org_project_roster(&self, actor: u64, org_id: u64, after: Option<OrgProjectRosterCursor>, limit: u32) -> Result<Page<OrgProjectRosterRow, OrgProjectRosterCursor>, PgErr> {
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(PgErr::Limit("LIMIT exceeds max_limit"));
      }
      let fetch_lim = i64::from(limit) + 1;
      let mut raw_li = match after {
        None => self.0.li(site::ORG_PROJECT_ROSTER_FIRST, (U64(actor), U64(org_id), fetch_lim)).await.map_err(PgErr::Pg)?,
        Some(cur) => self.0.li(site::ORG_PROJECT_ROSTER_NEXT, (U64(actor), U64(org_id), fetch_lim, U64(cur))).await.map_err(PgErr::Pg)?,
      };
      let has_more = raw_li.len() > limit as usize;
      if has_more {
        raw_li.truncate(limit as usize);
      }
      let next = has_more.then(|| raw_li.last().map(|r| r.get::<_, U64>(0).get())).flatten();
      let row_li = raw_li.into_iter().map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U64>(1).get(), r.get::<_, U8>(2).get(), r.get(3), r.get::<_, U64>(4).get())).collect();
      Ok(Page { row_li, next })
    }
    async fn org_project_set_cap(&self, actor: u64, project_id: u64, cap_minor: u64) -> Result<bool, PgErr> {
      self.0.one0(site::ORG_PROJECT_SET_CAP, (U64(actor), U64(project_id), U64(cap_minor))).await.map_err(PgErr::Pg)
    }
    async fn org_project_set_role(&self, actor: u64, uid: u64, org_id: u64, project_id: u64, member_id: u64, role: u8) -> Result<bool, PgErr> {
      self.0.one0(site::ORG_PROJECT_SET_ROLE, (U64(actor), U64(uid), U64(org_id), U64(project_id), U64(member_id), U8(role))).await.map_err(PgErr::Pg)
    }
    async fn org_project_ticket(&self, actor: u64, org_id: u64, project_id: u64, member_id: u64, request_id: u64) -> Result<Option<OrgProjectTicketRow>, PgErr> {
      let row = self.0.opt(site::ORG_PROJECT_TICKET, (U64(actor), U64(org_id), U64(project_id), U64(member_id), U64(request_id))).await.map_err(PgErr::Pg)?;
      Ok(row.map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U64>(1).get(), r.get(2), r.get(3), r.get::<_, U8>(4).get(), r.get::<_, U64>(5).get(), r.get::<_, U64>(6).get(), r.get::<_, U32>(7).get())))
    }
  }

  impl<C: Executor> ReportRaw for PgRaw<C> {
    async fn report_bind(&self, site_id: u64, org_id: u64) -> Result<Option<u64>, PgErr> {
      let val: Option<U64> = self.0.one0(site::REPORT_BIND, (U64(site_id), U64(org_id))).await.map_err(PgErr::Pg)?;
      Ok(val.map(U64::get))
    }
    async fn report_get(&self, period: u32) -> Result<Option<ReportGetRow>, PgErr> {
      let row = self.0.opt(site::REPORT_GET, (U32(period),)).await.map_err(PgErr::Pg)?;
      Ok(row.map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U64>(1).get(), r.get::<_, U128>(2).get(), r.get::<_, U64>(3).get(), r.get::<_, U128>(4).get(), r.get::<_, U128>(5).get(), r.get(6))))
    }
    async fn report_owner(&self) -> Result<Option<(u64, u64)>, PgErr> {
      let row = self.0.opt(site::REPORT_OWNER, ()).await.map_err(PgErr::Pg)?;
      Ok(row.map(|r| (r.get::<_, U64>(0).get(), r.get::<_, U64>(1).get())))
    }
    async fn report_publish(&self, arg: ReportPublishArg<'_>) -> Result<Option<u64>, PgErr> {
let ReportPublishArg {site_id,org_id,period,statement_id,end_ms,cpu_us,live_byte,byte_day,amount_minor,currency,} = arg;
      let val: Option<U64> = self.0.one0(site::REPORT_PUBLISH, (U64(site_id), U64(org_id), U32(period), U64(statement_id), U64(end_ms), U128(cpu_us), U64(live_byte), U128(byte_day), U128(amount_minor), currency)).await.map_err(PgErr::Pg)?;
      Ok(val.map(U64::get))
    }
  }

  impl<C: Conn> SiteRaw for PgRaw<C> {
    async fn close(self) -> Result<(), PgErr> {
      self.0.close().await.map_err(PgErr::Pg)
    }
  }
}

#[cfg(feature = "kv")]
mod kv_impl {
  use std::net::IpAddr;
  use base0_trait::stream::Page;
  use hivk::bin::{I64, Ip, U8, U32, U64, U128};
  use hivk::{ByteVec, OptRow};

  use super::{*, kv_const::*};
  use crate::kv::{KvErr, KvRaw};

  type AuditLogByActionKvRow = (U64, U64, U64, U64, String, U64, U64, Ip, ByteVec, U8, U64, U64, U64);
  type AuditLogByDeviceKvRow = (U64, U64, U64, U64, String, U64, U64, Ip, ByteVec, U8, U64, U64, U64);
  type AuditLogByIpKvRow = (U64, U64, U64, U64, String, U64, U64, Ip, ByteVec, U8, U64, U64, U64);
  type AuditLogByOpKvRow = (U64, U64, U64, U64, String, U64, U64, Ip, ByteVec, U8, U64, U64, U64);
  type AuditLogByUidKvRow = (U64, U64, U64, U64, String, U64, U64, Ip, ByteVec, U8, U64, U64, U64);
  type FxAtKvRow = (U64, U128, U64, String);
  type FxCurrencyGetKvRow = (U64, U8, U8);
  type FxCurrencyLiKvRow = (U64, String, U8, U8);
  type FxGetKvRow = (U64, U64, U64, U64, U128, String);
  type FxHistoryKvRow = (U64, U64, U64, U128, String);
  type IamAdminLiKvRow = (U64, U64, U64, U8);
  type IamMailLiKvRow = (U64, String, U64);
  type IamMailPrimaryKvRow = (U64, String, U64);
  type OrgProjectDbLiKvRow = (U64, U64, String, U64);
  type OrgProjectGetKvRow = (U64, U64, String);
  type OrgProjectPendingKvRow = (U64, U64, U64, U64, String, String, U8, U64);
  type OrgProjectRosterKvRow = (U64, U64, U8, String, U64);
  type OrgProjectTicketKvRow = (U64, U64, String, String, U8, U64, U64, U32);
  type BillByOrgKvRow = (U64, U64, U64, String, U64, String, U64, U128, U64, U128, U64, U8, U64);
  type BillByProjectKvRow = (U64, U64, U64, String, U64, String, U64, U128, U64, U128, U64, U8, U64);
  type BillCurrentKvRow = (U64, U128, U64);
  type BillExportKvRow = (String, U64, U128, U64, U128);
  type BillGetKvRow = (U64, U64, String, U64, U128, U64, U128, U64, U64);
  type BillHistoryKvRow = (U32, U64, String, U8, U128, U64, U128, U64, U128);
  type BillInventoryKvRow = (U64, U64, String, U64, U32, String);
  type BillLossLiKvRow = (String, U8, U32);
  type BillMeterPageKvRow = (U64, U64, U64, String, U64, String, U64, U128, U64, U128, U64, U8, U64);
  type BillPolicyGetKvRow = (U64, String, U8, U128, U64, U64, U64, U8, U64);
  type BillReceiptLiKvRow = (U64, U64, String, U128, String, U128, String, U128, String, U64, U32, U128);
  type BillSharePageKvRow = (U64, U64, U128, U64, U128);
  type BillSpendKvRow = (U64, String, String, U8, U64, U128, U64, U128);
  type BillStatementKvRow = (U64, U64, U64, U128, U64, U128, U128, String);
  type BillChannelLiKvRow = (U64, String, U8);
  type BillMethodCheckKvRow = (U64, U64, String);
  type BillMethodLiKvRow = (U64, U64, String, U8);
  type BillMethodLinkedKvRow = (U64, U64, U64, U32, String, U64);
  type BillMethodQueueKvRow = (U32, U64, U64, U64, U64, String, U64, String);
  type ReportGetKvRow = (U64, U64, U128, U64, U128, U128, String);

  impl RawErr for KvRaw {
    type Err = KvErr;
  }

  impl AuditLogRaw for KvRaw {
    async fn audit_log_action_id(&self, name: &str) -> Result<u64, KvErr> {
      let val: U64 = self.0.call_arg(AUDIT_LOG_ACTION_ID, (name,)).await.map_err(KvErr::Vk)?;
      Ok(val.get())
    }
    async fn audit_log_add(&self, uid: u64, device_id: u64, action: &str, op_id: u64, ip: Option<IpAddr>, val: &[u8]) -> Result<u64, KvErr> {
      let val: U64 = self.0.call_arg(AUDIT_LOG_ADD, (U64(uid), U64(device_id), action, U64(op_id), Ip(ip), val)).await.map_err(KvErr::Vk)?;
      Ok(val.get())
    }
    async fn audit_log_by_action(&self, action: &str, after: Option<AuditLogByActionCursor>, limit: u32) -> Result<Page<AuditLogByActionRow, AuditLogByActionCursor>, KvErr> {
      type KvPage = (Vec<AuditLogByActionKvRow>, Option<(U64, U64)>);
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(KvErr::Limit("LIMIT exceeds max_limit"));
      }
      let (raw_li, raw_next): KvPage = match after {
        None => self.0.call_arg(AUDIT_LOG_BY_ACTION, (action, U8(0), U32(limit))).await.map_err(KvErr::Vk)?,
        Some(cur) => self.0.call_arg(AUDIT_LOG_BY_ACTION, (action, U8(1), U32(limit), U64(cur.0), U64(cur.1))).await.map_err(KvErr::Vk)?,
      };
      Ok(Page {
        row_li: raw_li.into_iter().map(|(c0, c1, c2, c3, c4, c5, c6, c7, c8, c9, c10, c11, c12)| (c0.get(), c1.get(), c2.get(), c3.get(), c4, c5.get(), c6.get(), c7.0, c8.0, c9.get(), c10.get(), c11.get(), c12.get())).collect(),
        next: raw_next.map(|(c0, c1)| (c0.get(), c1.get())),
      })
    }
    async fn audit_log_by_device(&self, device_id: u64, after: Option<AuditLogByDeviceCursor>, limit: u32) -> Result<Page<AuditLogByDeviceRow, AuditLogByDeviceCursor>, KvErr> {
      type KvPage = (Vec<AuditLogByDeviceKvRow>, Option<(U64, U64)>);
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(KvErr::Limit("LIMIT exceeds max_limit"));
      }
      let (raw_li, raw_next): KvPage = match after {
        None => self.0.call_arg(AUDIT_LOG_BY_DEVICE, (U64(device_id), U8(0), U32(limit))).await.map_err(KvErr::Vk)?,
        Some(cur) => self.0.call_arg(AUDIT_LOG_BY_DEVICE, (U64(device_id), U8(1), U32(limit), U64(cur.0), U64(cur.1))).await.map_err(KvErr::Vk)?,
      };
      Ok(Page {
        row_li: raw_li.into_iter().map(|(c0, c1, c2, c3, c4, c5, c6, c7, c8, c9, c10, c11, c12)| (c0.get(), c1.get(), c2.get(), c3.get(), c4, c5.get(), c6.get(), c7.0, c8.0, c9.get(), c10.get(), c11.get(), c12.get())).collect(),
        next: raw_next.map(|(c0, c1)| (c0.get(), c1.get())),
      })
    }
    async fn audit_log_by_ip(&self, ip: Option<IpAddr>, after: Option<AuditLogByIpCursor>, limit: u32) -> Result<Page<AuditLogByIpRow, AuditLogByIpCursor>, KvErr> {
      type KvPage = (Vec<AuditLogByIpKvRow>, Option<(U64, U64)>);
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(KvErr::Limit("LIMIT exceeds max_limit"));
      }
      let (raw_li, raw_next): KvPage = match after {
        None => self.0.call_arg(AUDIT_LOG_BY_IP, (Ip(ip), U8(0), U32(limit))).await.map_err(KvErr::Vk)?,
        Some(cur) => self.0.call_arg(AUDIT_LOG_BY_IP, (Ip(ip), U8(1), U32(limit), U64(cur.0), U64(cur.1))).await.map_err(KvErr::Vk)?,
      };
      Ok(Page {
        row_li: raw_li.into_iter().map(|(c0, c1, c2, c3, c4, c5, c6, c7, c8, c9, c10, c11, c12)| (c0.get(), c1.get(), c2.get(), c3.get(), c4, c5.get(), c6.get(), c7.0, c8.0, c9.get(), c10.get(), c11.get(), c12.get())).collect(),
        next: raw_next.map(|(c0, c1)| (c0.get(), c1.get())),
      })
    }
    async fn audit_log_by_op(&self, op_id: u64, after: Option<AuditLogByOpCursor>, limit: u32) -> Result<Page<AuditLogByOpRow, AuditLogByOpCursor>, KvErr> {
      type KvPage = (Vec<AuditLogByOpKvRow>, Option<(U64, U64)>);
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(KvErr::Limit("LIMIT exceeds max_limit"));
      }
      let (raw_li, raw_next): KvPage = match after {
        None => self.0.call_arg(AUDIT_LOG_BY_OP, (U64(op_id), U8(0), U32(limit))).await.map_err(KvErr::Vk)?,
        Some(cur) => self.0.call_arg(AUDIT_LOG_BY_OP, (U64(op_id), U8(1), U32(limit), U64(cur.0), U64(cur.1))).await.map_err(KvErr::Vk)?,
      };
      Ok(Page {
        row_li: raw_li.into_iter().map(|(c0, c1, c2, c3, c4, c5, c6, c7, c8, c9, c10, c11, c12)| (c0.get(), c1.get(), c2.get(), c3.get(), c4, c5.get(), c6.get(), c7.0, c8.0, c9.get(), c10.get(), c11.get(), c12.get())).collect(),
        next: raw_next.map(|(c0, c1)| (c0.get(), c1.get())),
      })
    }
    async fn audit_log_by_uid(&self, uid: u64, after: Option<AuditLogByUidCursor>, limit: u32) -> Result<Page<AuditLogByUidRow, AuditLogByUidCursor>, KvErr> {
      type KvPage = (Vec<AuditLogByUidKvRow>, Option<(U64, U64)>);
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(KvErr::Limit("LIMIT exceeds max_limit"));
      }
      let (raw_li, raw_next): KvPage = match after {
        None => self.0.call_arg(AUDIT_LOG_BY_UID, (U64(uid), U8(0), U32(limit))).await.map_err(KvErr::Vk)?,
        Some(cur) => self.0.call_arg(AUDIT_LOG_BY_UID, (U64(uid), U8(1), U32(limit), U64(cur.0), U64(cur.1))).await.map_err(KvErr::Vk)?,
      };
      Ok(Page {
        row_li: raw_li.into_iter().map(|(c0, c1, c2, c3, c4, c5, c6, c7, c8, c9, c10, c11, c12)| (c0.get(), c1.get(), c2.get(), c3.get(), c4, c5.get(), c6.get(), c7.0, c8.0, c9.get(), c10.get(), c11.get(), c12.get())).collect(),
        next: raw_next.map(|(c0, c1)| (c0.get(), c1.get())),
      })
    }
    async fn audit_log_purge_before(&self, before_ts: u64, limit: i64) -> Result<u64, KvErr> {
      let val: U64 = self.0.call_arg(AUDIT_LOG_PURGE_BEFORE, (U64(before_ts), I64(limit))).await.map_err(KvErr::Vk)?;
      Ok(val.get())
    }
  }

  impl BillRaw for KvRaw {
    async fn bill_access(&self, actor: u64, org_id: u64, project_id: u64) -> Result<bool, KvErr> {
      self.0.call_arg(BILL_ACCESS, (U64(actor), U64(org_id), U64(project_id))).await.map_err(KvErr::Vk)
    }
    async fn bill_by_org(&self, actor: u64, period: u32, org_id: u64, after: Option<BillByOrgCursor>, limit: u32) -> Result<Page<BillByOrgRow, BillByOrgCursor>, KvErr> {
      type KvPage = (Vec<BillByOrgKvRow>, Option<U64>);
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(KvErr::Limit("LIMIT exceeds max_limit"));
      }
      let (raw_li, raw_next): KvPage = match after {
        None => self.0.call_arg(BILL_BY_ORG, (U64(actor), U32(period), U64(org_id), U8(0), U32(limit))).await.map_err(KvErr::Vk)?,
        Some(cur) => self.0.call_arg(BILL_BY_ORG, (U64(actor), U32(period), U64(org_id), U8(1), U32(limit), U64(cur))).await.map_err(KvErr::Vk)?,
      };
      Ok(Page {
        row_li: raw_li.into_iter().map(|(c0, c1, c2, c3, c4, c5, c6, c7, c8, c9, c10, c11, c12)| (c0.get(), c1.get(), c2.get(), c3, c4.get(), c5, c6.get(), c7.get(), c8.get(), c9.get(), c10.get(), c11.get(), c12.get())).collect(),
        next: raw_next.map(|v| v.get()),
      })
    }
    async fn bill_by_project(&self, actor: u64, period: u32, project_id: u64, org_id: u64, after: Option<BillByProjectCursor>, limit: u32) -> Result<Page<BillByProjectRow, BillByProjectCursor>, KvErr> {
      type KvPage = (Vec<BillByProjectKvRow>, Option<U64>);
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(KvErr::Limit("LIMIT exceeds max_limit"));
      }
      let (raw_li, raw_next): KvPage = match after {
        None => self.0.call_arg(BILL_BY_PROJECT, (U64(actor), U32(period), U64(project_id), U64(org_id), U8(0), U32(limit))).await.map_err(KvErr::Vk)?,
        Some(cur) => self.0.call_arg(BILL_BY_PROJECT, (U64(actor), U32(period), U64(project_id), U64(org_id), U8(1), U32(limit), U64(cur))).await.map_err(KvErr::Vk)?,
      };
      Ok(Page {
        row_li: raw_li.into_iter().map(|(c0, c1, c2, c3, c4, c5, c6, c7, c8, c9, c10, c11, c12)| (c0.get(), c1.get(), c2.get(), c3, c4.get(), c5, c6.get(), c7.get(), c8.get(), c9.get(), c10.get(), c11.get(), c12.get())).collect(),
        next: raw_next.map(|v| v.get()),
      })
    }
    async fn bill_close(&self, arg: BillCloseArg<'_>) -> Result<Option<u64>, KvErr> {
let BillCloseArg {org_id,period,policy_id,end_ms,last_id,binding_id,cpu_us,live_byte,byte_day,amount_minor,source_ref,} = arg;
      let val: Option<U64> = self.0.call_arg(BILL_CLOSE, (U64(org_id), U32(period), U64(policy_id), U64(end_ms), U64(last_id), U64(binding_id), U128(cpu_us), U64(live_byte), U128(byte_day), U128(amount_minor), source_ref)).await.map_err(KvErr::Vk)?;
      Ok(val.map(U64::get))
    }
    async fn bill_current(&self, org_id: u64, period: u32) -> Result<Option<BillCurrentRow>, KvErr> {
      let OptRow(row): OptRow<BillCurrentKvRow> = self.0.call_arg(BILL_CURRENT, (U64(org_id), U32(period))).await.map_err(KvErr::Vk)?;
      Ok(row.map(|(c0, c1, c2)| (c0.get(), c1.get(), c2.get())))
    }
    async fn bill_estimate(&self, org_id: u64, period: u32, as_of_ms: u64, amount_minor: u128, last_id: u64, binding_id: u64) -> Result<bool, KvErr> {
      self.0.call_arg(BILL_ESTIMATE, (U64(org_id), U32(period), U64(as_of_ms), U128(amount_minor), U64(last_id), U64(binding_id))).await.map_err(KvErr::Vk)
    }
    async fn bill_export(&self, arg: BillExportArg<'_>) -> Result<Option<BillExportRow>, KvErr> {
let BillExportArg {actor,org_id,project_id,ref_id,period,origin,engine,db_id,} = arg;
      let OptRow(row): OptRow<BillExportKvRow> = self.0.call_arg(BILL_EXPORT, (U64(actor), U64(org_id), U64(project_id), U64(ref_id), U32(period), U64(origin), engine, U64(db_id))).await.map_err(KvErr::Vk)?;
      Ok(row.map(|(c0, c1, c2, c3, c4)| (c0, c1.get(), c2.get(), c3.get(), c4.get())))
    }
    async fn bill_get(&self, period: u32, origin: u64, engine: &str, db_id: u64) -> Result<Option<BillGetRow>, KvErr> {
      let OptRow(row): OptRow<BillGetKvRow> = self.0.call_arg(BILL_GET, (U32(period), U64(origin), engine, U64(db_id))).await.map_err(KvErr::Vk)?;
      Ok(row.map(|(c0, c1, c2, c3, c4, c5, c6, c7, c8)| (c0.get(), c1.get(), c2, c3.get(), c4.get(), c5.get(), c6.get(), c7.get(), c8.get())))
    }
    async fn bill_history(&self, actor: u64, org_id: u64, after: Option<BillHistoryCursor>, limit: u32) -> Result<Page<BillHistoryRow, BillHistoryCursor>, KvErr> {
      type KvPage = (Vec<BillHistoryKvRow>, Option<U32>);
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(KvErr::Limit("LIMIT exceeds max_limit"));
      }
      let (raw_li, raw_next): KvPage = match after {
        None => self.0.call_arg(BILL_HISTORY, (U64(actor), U64(org_id), U8(0), U32(limit))).await.map_err(KvErr::Vk)?,
        Some(cur) => self.0.call_arg(BILL_HISTORY, (U64(actor), U64(org_id), U8(1), U32(limit), U32(cur))).await.map_err(KvErr::Vk)?,
      };
      Ok(Page {
        row_li: raw_li.into_iter().map(|(c0, c1, c2, c3, c4, c5, c6, c7, c8)| (c0.get(), c1.get(), c2, c3.get(), c4.get(), c5.get(), c6.get(), c7.get(), c8.get())).collect(),
        next: raw_next.map(|v| v.get()),
      })
    }
    async fn bill_inventory(&self, org_id: u64, period: u32, after: Option<BillInventoryCursor>, limit: u32) -> Result<Page<BillInventoryRow, BillInventoryCursor>, KvErr> {
      type KvPage = (Vec<BillInventoryKvRow>, Option<U64>);
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(KvErr::Limit("LIMIT exceeds max_limit"));
      }
      let (raw_li, raw_next): KvPage = match after {
        None => self.0.call_arg(BILL_INVENTORY, (U64(org_id), U32(period), U8(0), U32(limit))).await.map_err(KvErr::Vk)?,
        Some(cur) => self.0.call_arg(BILL_INVENTORY, (U64(org_id), U32(period), U8(1), U32(limit), U64(cur))).await.map_err(KvErr::Vk)?,
      };
      Ok(Page {
        row_li: raw_li.into_iter().map(|(c0, c1, c2, c3, c4, c5)| (c0.get(), c1.get(), c2, c3.get(), c4.get(), c5)).collect(),
        next: raw_next.map(|v| v.get()),
      })
    }
    async fn bill_loss_get(&self, actor: u64, org_id: u64, channel_id: u64, paid_code: &str) -> Result<Option<(u32,)>, KvErr> {
      let OptRow(row): OptRow<(U32,)> = self.0.call_arg(BILL_LOSS_GET, (U64(actor), U64(org_id), U64(channel_id), paid_code)).await.map_err(KvErr::Vk)?;
      Ok(row.map(|(c0,)| (c0.get(),)))
    }
    async fn bill_loss_li(&self, actor: u64, org_id: u64, channel_id: u64) -> Result<Vec<BillLossLiRow>, KvErr> {
      let row_li: Vec<BillLossLiKvRow> = self.0.call_arg(BILL_LOSS_LI, (U64(actor), U64(org_id), U64(channel_id))).await.map_err(KvErr::Vk)?;
      Ok(row_li.into_iter().map(|(c0, c1, c2)| (c0, c1.get(), c2.get())).collect())
    }
    async fn bill_loss_set(&self, actor: u64, org_id: u64, channel_id: u64, paid_code: &str, loss_ppm: u32) -> Result<Option<u64>, KvErr> {
      let val: Option<U64> = self.0.call_arg(BILL_LOSS_SET, (U64(actor), U64(org_id), U64(channel_id), paid_code, U32(loss_ppm))).await.map_err(KvErr::Vk)?;
      Ok(val.map(U64::get))
    }
    async fn bill_meter_page(&self, period: u32, org_id: u64, after: Option<BillMeterPageCursor>, limit: u32) -> Result<Page<BillMeterPageRow, BillMeterPageCursor>, KvErr> {
      type KvPage = (Vec<BillMeterPageKvRow>, Option<U64>);
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(KvErr::Limit("LIMIT exceeds max_limit"));
      }
      let (raw_li, raw_next): KvPage = match after {
        None => self.0.call_arg(BILL_METER_PAGE, (U32(period), U64(org_id), U8(0), U32(limit))).await.map_err(KvErr::Vk)?,
        Some(cur) => self.0.call_arg(BILL_METER_PAGE, (U32(period), U64(org_id), U8(1), U32(limit), U64(cur))).await.map_err(KvErr::Vk)?,
      };
      Ok(Page {
        row_li: raw_li.into_iter().map(|(c0, c1, c2, c3, c4, c5, c6, c7, c8, c9, c10, c11, c12)| (c0.get(), c1.get(), c2.get(), c3, c4.get(), c5, c6.get(), c7.get(), c8.get(), c9.get(), c10.get(), c11.get(), c12.get())).collect(),
        next: raw_next.map(|v| v.get()),
      })
    }
    async fn bill_policy_get(&self, org_id: u64, period: u32) -> Result<Option<BillPolicyGetRow>, KvErr> {
      let OptRow(row): OptRow<BillPolicyGetKvRow> = self.0.call_arg(BILL_POLICY_GET, (U64(org_id), U32(period))).await.map_err(KvErr::Vk)?;
      Ok(row.map(|(c0, c1, c2, c3, c4, c5, c6, c7, c8)| (c0.get(), c1, c2.get(), c3.get(), c4.get(), c5.get(), c6.get(), c7.get(), c8.get())))
    }
    async fn bill_policy_limit(&self, actor: u64, org_id: u64, period: u32, limited: u8, cap_minor: u64) -> Result<bool, KvErr> {
      self.0.call_arg(BILL_POLICY_LIMIT, (U64(actor), U64(org_id), U32(period), U8(limited), U64(cap_minor))).await.map_err(KvErr::Vk)
    }
    async fn bill_policy_open(&self, arg: BillPolicyOpenArg<'_>) -> Result<Option<u64>, KvErr> {
let BillPolicyOpenArg {org_id,period,currency,free,free_cpu_us,free_byte,cpu_million_ms_minor,gb_month_minor,} = arg;
      let val: Option<U64> = self.0.call_arg(BILL_POLICY_OPEN, (U64(org_id), U32(period), currency, U8(free), U128(free_cpu_us), U64(free_byte), U64(cpu_million_ms_minor), U64(gb_month_minor))).await.map_err(KvErr::Vk)?;
      Ok(val.map(U64::get))
    }
    async fn bill_price_add(&self, org_id: u64, period: u32, policy_id: u64, product: &str, cpu_million_ms_minor: u64, gb_month_minor: u64) -> Result<Option<u64>, KvErr> {
      let val: Option<U64> = self.0.call_arg(BILL_PRICE_ADD, (U64(org_id), U32(period), U64(policy_id), product, U64(cpu_million_ms_minor), U64(gb_month_minor))).await.map_err(KvErr::Vk)?;
      Ok(val.map(U64::get))
    }
    async fn bill_price_get(&self, policy_id: u64, category: u8, product: &str) -> Result<Option<(u64, u64)>, KvErr> {
      let OptRow(row): OptRow<(U64, U64)> = self.0.call_arg(BILL_PRICE_GET, (U64(policy_id), U8(category), product)).await.map_err(KvErr::Vk)?;
      Ok(row.map(|(c0, c1)| (c0.get(), c1.get())))
    }
    async fn bill_receipt_add(&self, arg: BillReceiptAddArg<'_>) -> Result<Option<u64>, KvErr> {
let BillReceiptAddArg {org_id,paid_ms,book_code,book_atom,base_code,base_atom,paid_code,paid_minor,channel_id,loss_ppm,loss_minor,quote_ref,payment_ref,} = arg;
      let val: Option<U64> = self.0.call_arg(BILL_RECEIPT_ADD, (U64(org_id), U64(paid_ms), book_code, U128(book_atom), base_code, U128(base_atom), paid_code, U128(paid_minor), U64(channel_id), U32(loss_ppm), U128(loss_minor), quote_ref, payment_ref)).await.map_err(KvErr::Vk)?;
      Ok(val.map(U64::get))
    }
    async fn bill_receipt_li(&self, actor: u64, org_id: u64, before_id: u64) -> Result<Vec<BillReceiptLiRow>, KvErr> {
      let row_li: Vec<BillReceiptLiKvRow> = self.0.call_arg(BILL_RECEIPT_LI, (U64(actor), U64(org_id), U64(before_id))).await.map_err(KvErr::Vk)?;
      Ok(row_li.into_iter().map(|(c0, c1, c2, c3, c4, c5, c6, c7, c8, c9, c10, c11)| (c0.get(), c1.get(), c2, c3.get(), c4, c5.get(), c6, c7.get(), c8, c9.get(), c10.get(), c11.get())).collect())
    }
    async fn bill_record(&self, arg: BillRecordArg<'_>) -> Result<Option<u64>, KvErr> {
let BillRecordArg {period,project_id,origin,engine,db_id,org_id,label,as_of_ms,cpu_us,live_byte,byte_day,share_cnt,binding_id,} = arg;
      let val: Option<U64> = self.0.call_arg(BILL_RECORD, (U32(period), U64(project_id), U64(origin), engine, U64(db_id), U64(org_id), label, U64(as_of_ms), U128(cpu_us), U64(live_byte), U128(byte_day), U64(share_cnt), U64(binding_id))).await.map_err(KvErr::Vk)?;
      Ok(val.map(U64::get))
    }
    async fn bill_schedule(&self, arg: BillScheduleArg<'_>) -> Result<Option<u64>, KvErr> {
let BillScheduleArg {actor,org_id,project_id,origin,engine,db_id,ref_set,ref_id,period,binding_id,} = arg;
      let val: Option<U64> = self.0.call_arg(BILL_SCHEDULE, (U64(actor), U64(org_id), U64(project_id), U64(origin), engine, U64(db_id), U8(ref_set), U64(ref_id), U32(period), U64(binding_id))).await.map_err(KvErr::Vk)?;
      Ok(val.map(U64::get))
    }
    async fn bill_share_add(&self, arg: BillShareAddArg) -> Result<Option<u64>, KvErr> {
let BillShareAddArg {org_id,period,usage_id,as_of_ms,pos,user_id,cpu_us,live_byte,byte_day,} = arg;
      let val: Option<U64> = self.0.call_arg(BILL_SHARE_ADD, (U64(org_id), U32(period), U64(usage_id), U64(as_of_ms), U64(pos), U64(user_id), U128(cpu_us), U64(live_byte), U128(byte_day))).await.map_err(KvErr::Vk)?;
      Ok(val.map(U64::get))
    }
    async fn bill_share_page(&self, usage_id: u64, as_of_ms: u64, after: Option<BillSharePageCursor>, limit: u32) -> Result<Page<BillSharePageRow, BillSharePageCursor>, KvErr> {
      type KvPage = (Vec<BillSharePageKvRow>, Option<U64>);
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(KvErr::Limit("LIMIT exceeds max_limit"));
      }
      let (raw_li, raw_next): KvPage = match after {
        None => self.0.call_arg(BILL_SHARE_PAGE, (U64(usage_id), U64(as_of_ms), U8(0), U32(limit))).await.map_err(KvErr::Vk)?,
        Some(cur) => self.0.call_arg(BILL_SHARE_PAGE, (U64(usage_id), U64(as_of_ms), U8(1), U32(limit), U64(cur))).await.map_err(KvErr::Vk)?,
      };
      Ok(Page {
        row_li: raw_li.into_iter().map(|(c0, c1, c2, c3, c4)| (c0.get(), c1.get(), c2.get(), c3.get(), c4.get())).collect(),
        next: raw_next.map(|v| v.get()),
      })
    }
    async fn bill_spend(&self, actor: u64, period: u32, after: Option<BillSpendCursor>, limit: u32) -> Result<Page<BillSpendRow, BillSpendCursor>, KvErr> {
      type KvPage = (Vec<BillSpendKvRow>, Option<U64>);
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(KvErr::Limit("LIMIT exceeds max_limit"));
      }
      let (raw_li, raw_next): KvPage = match after {
        None => self.0.call_arg(BILL_SPEND, (U64(actor), U32(period), U8(0), U32(limit))).await.map_err(KvErr::Vk)?,
        Some(cur) => self.0.call_arg(BILL_SPEND, (U64(actor), U32(period), U8(1), U32(limit), U64(cur))).await.map_err(KvErr::Vk)?,
      };
      Ok(Page {
        row_li: raw_li.into_iter().map(|(c0, c1, c2, c3, c4, c5, c6, c7)| (c0.get(), c1, c2, c3.get(), c4.get(), c5.get(), c6.get(), c7.get())).collect(),
        next: raw_next.map(|v| v.get()),
      })
    }
    async fn bill_statement(&self, actor: u64, org_id: u64, period: u32) -> Result<Option<BillStatementRow>, KvErr> {
      let OptRow(row): OptRow<BillStatementKvRow> = self.0.call_arg(BILL_STATEMENT, (U64(actor), U64(org_id), U32(period))).await.map_err(KvErr::Vk)?;
      Ok(row.map(|(c0, c1, c2, c3, c4, c5, c6, c7)| (c0.get(), c1.get(), c2.get(), c3.get(), c4.get(), c5.get(), c6.get(), c7)))
    }
    async fn bill_tail(&self, org_id: u64, period: u32) -> Result<Option<u64>, KvErr> {
      let val: Option<U64> = self.0.call_arg(BILL_TAIL, (U64(org_id), U32(period))).await.map_err(KvErr::Vk)?;
      Ok(val.map(U64::get))
    }
  }

  impl BillChannelRaw for KvRaw {
    async fn bill_channel_add(&self, merchant_ref: &str, label: &str) -> Result<Option<u64>, KvErr> {
      let val: Option<U64> = self.0.call_arg(BILL_CHANNEL_ADD, (merchant_ref, label)).await.map_err(KvErr::Vk)?;
      Ok(val.map(U64::get))
    }
    async fn bill_channel_currency_set(&self, channel_id: u64, paid_code: &str, enabled: u8) -> Result<Option<u64>, KvErr> {
      let val: Option<U64> = self.0.call_arg(BILL_CHANNEL_CURRENCY_SET, (U64(channel_id), paid_code, U8(enabled))).await.map_err(KvErr::Vk)?;
      Ok(val.map(U64::get))
    }
    async fn bill_channel_get(&self, id: u64) -> Result<Option<(String, u8)>, KvErr> {
      let OptRow(row): OptRow<(String, U8)> = self.0.call_arg(BILL_CHANNEL_GET, (U64(id),)).await.map_err(KvErr::Vk)?;
      Ok(row.map(|(c0, c1)| (c0, c1.get())))
    }
    async fn bill_channel_li(&self, after: Option<BillChannelLiCursor>, limit: u32) -> Result<Page<BillChannelLiRow, BillChannelLiCursor>, KvErr> {
      type KvPage = (Vec<BillChannelLiKvRow>, Option<U64>);
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(KvErr::Limit("LIMIT exceeds max_limit"));
      }
      let (raw_li, raw_next): KvPage = match after {
        None => self.0.call_arg(BILL_CHANNEL_LI, (U8(0), U32(limit))).await.map_err(KvErr::Vk)?,
        Some(cur) => self.0.call_arg(BILL_CHANNEL_LI, (U8(1), U32(limit), U64(cur))).await.map_err(KvErr::Vk)?,
      };
      Ok(Page {
        row_li: raw_li.into_iter().map(|(c0, c1, c2)| (c0.get(), c1, c2.get())).collect(),
        next: raw_next.map(|v| v.get()),
      })
    }
    async fn bill_channel_set(&self, id: u64, label: &str, enabled: u8) -> Result<bool, KvErr> {
      self.0.call_arg(BILL_CHANNEL_SET, (U64(id), label, U8(enabled))).await.map_err(KvErr::Vk)
    }
  }

  impl BillMethodRaw for KvRaw {
    async fn bill_method_add(&self, actor: u64, channel_id: u64, vault_ref: &str, label: &str) -> Result<Option<u64>, KvErr> {
      let val: Option<U64> = self.0.call_arg(BILL_METHOD_ADD, (U64(actor), U64(channel_id), vault_ref, label)).await.map_err(KvErr::Vk)?;
      Ok(val.map(U64::get))
    }
    async fn bill_method_approve(&self, actor: u64, org_id: u64, id: u64, priority: u32) -> Result<bool, KvErr> {
      self.0.call_arg(BILL_METHOD_APPROVE, (U64(actor), U64(org_id), U64(id), U32(priority))).await.map_err(KvErr::Vk)
    }
    async fn bill_method_check(&self, org_id: u64, id: u64, currency: &str, amount_minor: u64) -> Result<Option<BillMethodCheckRow>, KvErr> {
      let OptRow(row): OptRow<BillMethodCheckKvRow> = self.0.call_arg(BILL_METHOD_CHECK, (U64(org_id), U64(id), currency, U64(amount_minor))).await.map_err(KvErr::Vk)?;
      Ok(row.map(|(c0, c1, c2)| (c0.get(), c1.get(), c2)))
    }
    async fn bill_method_detach(&self, actor: u64, method_id: u64) -> Result<bool, KvErr> {
      self.0.call_arg(BILL_METHOD_DETACH, (U64(actor), U64(method_id))).await.map_err(KvErr::Vk)
    }
    async fn bill_method_li(&self, actor: u64, after: Option<BillMethodLiCursor>, limit: u32) -> Result<Page<BillMethodLiRow, BillMethodLiCursor>, KvErr> {
      type KvPage = (Vec<BillMethodLiKvRow>, Option<U64>);
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(KvErr::Limit("LIMIT exceeds max_limit"));
      }
      let (raw_li, raw_next): KvPage = match after {
        None => self.0.call_arg(BILL_METHOD_LI, (U64(actor), U8(0), U32(limit))).await.map_err(KvErr::Vk)?,
        Some(cur) => self.0.call_arg(BILL_METHOD_LI, (U64(actor), U8(1), U32(limit), U64(cur))).await.map_err(KvErr::Vk)?,
      };
      Ok(Page {
        row_li: raw_li.into_iter().map(|(c0, c1, c2, c3)| (c0.get(), c1.get(), c2, c3.get())).collect(),
        next: raw_next.map(|v| v.get()),
      })
    }
    async fn bill_method_linked(&self, actor: u64, method_id: u64, after: Option<BillMethodLinkedCursor>, limit: u32) -> Result<Page<BillMethodLinkedRow, BillMethodLinkedCursor>, KvErr> {
      type KvPage = (Vec<BillMethodLinkedKvRow>, Option<U64>);
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(KvErr::Limit("LIMIT exceeds max_limit"));
      }
      let (raw_li, raw_next): KvPage = match after {
        None => self.0.call_arg(BILL_METHOD_LINKED, (U64(actor), U64(method_id), U8(0), U32(limit))).await.map_err(KvErr::Vk)?,
        Some(cur) => self.0.call_arg(BILL_METHOD_LINKED, (U64(actor), U64(method_id), U8(1), U32(limit), U64(cur))).await.map_err(KvErr::Vk)?,
      };
      Ok(Page {
        row_li: raw_li.into_iter().map(|(c0, c1, c2, c3, c4, c5)| (c0.get(), c1.get(), c2.get(), c3.get(), c4, c5.get())).collect(),
        next: raw_next.map(|v| v.get()),
      })
    }
    async fn bill_method_offer(&self, actor: u64, org_id: u64, method_id: u64, member_id: u64, currency: &str, cap_minor: u64) -> Result<Option<u64>, KvErr> {
      let val: Option<U64> = self.0.call_arg(BILL_METHOD_OFFER, (U64(actor), U64(org_id), U64(method_id), U64(member_id), currency, U64(cap_minor))).await.map_err(KvErr::Vk)?;
      Ok(val.map(U64::get))
    }
    async fn bill_method_queue(&self, actor: u64, org_id: u64, after: Option<BillMethodQueueCursor>, limit: u32) -> Result<Page<BillMethodQueueRow, BillMethodQueueCursor>, KvErr> {
      type KvPage = (Vec<BillMethodQueueKvRow>, Option<(U32, U64)>);
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(KvErr::Limit("LIMIT exceeds max_limit"));
      }
      let (raw_li, raw_next): KvPage = match after {
        None => self.0.call_arg(BILL_METHOD_QUEUE, (U64(actor), U64(org_id), U8(0), U32(limit))).await.map_err(KvErr::Vk)?,
        Some(cur) => self.0.call_arg(BILL_METHOD_QUEUE, (U64(actor), U64(org_id), U8(1), U32(limit), U32(cur.0), U64(cur.1))).await.map_err(KvErr::Vk)?,
      };
      Ok(Page {
        row_li: raw_li.into_iter().map(|(c0, c1, c2, c3, c4, c5, c6, c7)| (c0.get(), c1.get(), c2.get(), c3.get(), c4.get(), c5, c6.get(), c7)).collect(),
        next: raw_next.map(|(c0, c1)| (c0.get(), c1.get())),
      })
    }
    async fn bill_method_revoke(&self, actor: u64, org_id: u64, id: u64) -> Result<bool, KvErr> {
      self.0.call_arg(BILL_METHOD_REVOKE, (U64(actor), U64(org_id), U64(id))).await.map_err(KvErr::Vk)
    }
  }

  impl FxRaw for KvRaw {
    async fn fx_add(&self, arg: FxAddArg<'_>) -> Result<Option<u64>, KvErr> {
let FxAddArg {base_id,quote_id,window_ms,valid_ms,expires_ms,rate_e12,source_ref,} = arg;
      let val: Option<U64> = self.0.call_arg(FX_ADD, (U64(base_id), U64(quote_id), U64(window_ms), U64(valid_ms), U64(expires_ms), U128(rate_e12), source_ref)).await.map_err(KvErr::Vk)?;
      Ok(val.map(U64::get))
    }
    async fn fx_at(&self, base_id: u64, quote_id: u64, now_ms: u64) -> Result<Option<FxAtRow>, KvErr> {
      let OptRow(row): OptRow<FxAtKvRow> = self.0.call_arg(FX_AT, (U64(base_id), U64(quote_id), U64(now_ms))).await.map_err(KvErr::Vk)?;
      Ok(row.map(|(c0, c1, c2, c3)| (c0.get(), c1.get(), c2.get(), c3)))
    }
    async fn fx_currency_disable(&self, id: u64) -> Result<bool, KvErr> {
      self.0.call_arg(FX_CURRENCY_DISABLE, (U64(id),)).await.map_err(KvErr::Vk)
    }
    async fn fx_currency_enable(&self, id: u64) -> Result<bool, KvErr> {
      self.0.call_arg(FX_CURRENCY_ENABLE, (U64(id),)).await.map_err(KvErr::Vk)
    }
    async fn fx_currency_get(&self, code: &str) -> Result<Option<FxCurrencyGetRow>, KvErr> {
      let OptRow(row): OptRow<FxCurrencyGetKvRow> = self.0.call_arg(FX_CURRENCY_GET, (code,)).await.map_err(KvErr::Vk)?;
      Ok(row.map(|(c0, c1, c2)| (c0.get(), c1.get(), c2.get())))
    }
    async fn fx_currency_li(&self) -> Result<Vec<FxCurrencyLiRow>, KvErr> {
      let row_li: Vec<FxCurrencyLiKvRow> = self.0.call_arg(FX_CURRENCY_LI, ()).await.map_err(KvErr::Vk)?;
      Ok(row_li.into_iter().map(|(c0, c1, c2, c3)| (c0.get(), c1, c2.get(), c3.get())).collect())
    }
    async fn fx_currency_seed(&self) -> Result<(), KvErr> {
      self.0.call_arg(FX_CURRENCY_SEED, ()).await.map_err(KvErr::Vk)
    }
    async fn fx_get(&self, id: u64) -> Result<Option<FxGetRow>, KvErr> {
      let OptRow(row): OptRow<FxGetKvRow> = self.0.call_arg(FX_GET, (U64(id),)).await.map_err(KvErr::Vk)?;
      Ok(row.map(|(c0, c1, c2, c3, c4, c5)| (c0.get(), c1.get(), c2.get(), c3.get(), c4.get(), c5)))
    }
    async fn fx_history(&self, base_id: u64, quote_id: u64, before_ms: u64) -> Result<Vec<FxHistoryRow>, KvErr> {
      let row_li: Vec<FxHistoryKvRow> = self.0.call_arg(FX_HISTORY, (U64(base_id), U64(quote_id), U64(before_ms))).await.map_err(KvErr::Vk)?;
      Ok(row_li.into_iter().map(|(c0, c1, c2, c3, c4)| (c0.get(), c1.get(), c2.get(), c3.get(), c4)).collect())
    }
  }

  impl IamAdminRaw for KvRaw {
    async fn iam_admin_li(&self) -> Result<Vec<IamAdminLiRow>, KvErr> {
      let row_li: Vec<IamAdminLiKvRow> = self.0.call_arg(IAM_ADMIN_LI, ()).await.map_err(KvErr::Vk)?;
      Ok(row_li.into_iter().map(|(c0, c1, c2, c3)| (c0.get(), c1.get(), c2.get(), c3.get())).collect())
    }
    async fn iam_admin_rm(&self, uid: u64) -> Result<bool, KvErr> {
      self.0.call_arg(IAM_ADMIN_RM, (U64(uid),)).await.map_err(KvErr::Vk)
    }
    async fn iam_admin_role(&self, uid: u64) -> Result<Option<u8>, KvErr> {
      let val: Option<U8> = self.0.call_arg(IAM_ADMIN_ROLE, (U64(uid),)).await.map_err(KvErr::Vk)?;
      Ok(val.map(U8::get))
    }
    async fn iam_admin_set(&self, uid: u64, op_id: u64, role: u8) -> Result<(), KvErr> {
      self.0.call_arg(IAM_ADMIN_SET, (U64(uid), U64(op_id), U8(role))).await.map_err(KvErr::Vk)
    }
  }

  impl IamAgentRaw for KvRaw {
    async fn iam_agent_get(&self, id: u64) -> Result<Option<String>, KvErr> {
      self.0.call_arg(IAM_AGENT_GET, (U64(id),)).await.map_err(KvErr::Vk)
    }
    async fn iam_agent_id_by_hash(&self, hash: u128) -> Result<Option<u64>, KvErr> {
      let val: Option<U64> = self.0.call_arg(IAM_AGENT_ID_BY_HASH, (U128(hash),)).await.map_err(KvErr::Vk)?;
      Ok(val.map(U64::get))
    }
    async fn iam_agent_intern(&self, hash: u128, val: &str) -> Result<u64, KvErr> {
      let val: U64 = self.0.call_arg(IAM_AGENT_INTERN, (U128(hash), val)).await.map_err(KvErr::Vk)?;
      Ok(val.get())
    }
  }

  impl IamDeviceRaw for KvRaw {
    async fn iam_device_add(&self, agent_id: u64, token: &[u8]) -> Result<u64, KvErr> {
      let val: U64 = self.0.call_arg(IAM_DEVICE_ADD, (U64(agent_id), token)).await.map_err(KvErr::Vk)?;
      Ok(val.get())
    }
    async fn iam_device_by_token(&self, token: &[u8]) -> Result<Option<(u64, u64)>, KvErr> {
      let OptRow(row): OptRow<(U64, U64)> = self.0.call_arg(IAM_DEVICE_BY_TOKEN, (token,)).await.map_err(KvErr::Vk)?;
      Ok(row.map(|(c0, c1)| (c0.get(), c1.get())))
    }
    async fn iam_device_rm(&self, device_id: u64) -> Result<bool, KvErr> {
      self.0.call_arg(IAM_DEVICE_RM, (U64(device_id),)).await.map_err(KvErr::Vk)
    }
    async fn iam_device_set_agent(&self, device_id: u64, agent_id: u64) -> Result<bool, KvErr> {
      self.0.call_arg(IAM_DEVICE_SET_AGENT, (U64(device_id), U64(agent_id))).await.map_err(KvErr::Vk)
    }
  }

  impl IamMailRaw for KvRaw {
    async fn iam_mail_bind(&self, uid: u64, host: &str, prefix: &str) -> Result<Option<u64>, KvErr> {
      let val: Option<U64> = self.0.call_arg(IAM_MAIL_BIND, (U64(uid), host, prefix)).await.map_err(KvErr::Vk)?;
      Ok(val.map(U64::get))
    }
    async fn iam_mail_intern(&self, host: &str, prefix: &str) -> Result<u64, KvErr> {
      let val: U64 = self.0.call_arg(IAM_MAIL_INTERN, (host, prefix)).await.map_err(KvErr::Vk)?;
      Ok(val.get())
    }
    async fn iam_mail_li(&self, uid: u64) -> Result<Vec<IamMailLiRow>, KvErr> {
      let row_li: Vec<IamMailLiKvRow> = self.0.call_arg(IAM_MAIL_LI, (U64(uid),)).await.map_err(KvErr::Vk)?;
      Ok(row_li.into_iter().map(|(c0, c1, c2)| (c0.get(), c1, c2.get())).collect())
    }
    async fn iam_mail_primary(&self, uid: u64) -> Result<Option<IamMailPrimaryRow>, KvErr> {
      let OptRow(row): OptRow<IamMailPrimaryKvRow> = self.0.call_arg(IAM_MAIL_PRIMARY, (U64(uid),)).await.map_err(KvErr::Vk)?;
      Ok(row.map(|(c0, c1, c2)| (c0.get(), c1, c2.get())))
    }
    async fn iam_mail_set_primary(&self, uid: u64, mail_id: u64) -> Result<bool, KvErr> {
      self.0.call_arg(IAM_MAIL_SET_PRIMARY, (U64(uid), U64(mail_id))).await.map_err(KvErr::Vk)
    }
    async fn iam_mail_uid_by_addr(&self, host: &str, prefix: &str) -> Result<Option<u64>, KvErr> {
      let val: Option<U64> = self.0.call_arg(IAM_MAIL_UID_BY_ADDR, (host, prefix)).await.map_err(KvErr::Vk)?;
      Ok(val.map(U64::get))
    }
    async fn iam_mail_unbind(&self, uid: u64, host: &str, prefix: &str) -> Result<bool, KvErr> {
      self.0.call_arg(IAM_MAIL_UNBIND, (U64(uid), host, prefix)).await.map_err(KvErr::Vk)
    }
  }

  impl IamSignedRaw for KvRaw {
    async fn iam_signed_cur_uid(&self, device_id: u64) -> Result<Option<u64>, KvErr> {
      let val: Option<U64> = self.0.call_arg(IAM_SIGNED_CUR_UID, (U64(device_id),)).await.map_err(KvErr::Vk)?;
      Ok(val.map(U64::get))
    }
    async fn iam_signed_device_li(&self, uid: u64) -> Result<Vec<(u64, u64)>, KvErr> {
      let row_li: Vec<(U64, U64)> = self.0.call_arg(IAM_SIGNED_DEVICE_LI, (U64(uid),)).await.map_err(KvErr::Vk)?;
      Ok(row_li.into_iter().map(|(c0, c1)| (c0.get(), c1.get())).collect())
    }
    async fn iam_signed_history_uid_li(&self, device_id: u64) -> Result<Vec<u64>, KvErr> {
      let val_li: Vec<U64> = self.0.call_arg(IAM_SIGNED_HISTORY_UID_LI, (U64(device_id),)).await.map_err(KvErr::Vk)?;
      Ok(val_li.into_iter().map(|v| v.get()).collect())
    }
    async fn iam_signed_sign_in(&self, device_id: u64, uid: u64) -> Result<u64, KvErr> {
      let val: U64 = self.0.call_arg(IAM_SIGNED_SIGN_IN, (U64(device_id), U64(uid))).await.map_err(KvErr::Vk)?;
      Ok(val.get())
    }
    async fn iam_signed_sign_out(&self, device_id: u64, uid: u64) -> Result<bool, KvErr> {
      self.0.call_arg(IAM_SIGNED_SIGN_OUT, (U64(device_id), U64(uid))).await.map_err(KvErr::Vk)
    }
    async fn iam_signed_sign_out_device(&self, device_id: u64) -> Result<u64, KvErr> {
      let val: U64 = self.0.call_arg(IAM_SIGNED_SIGN_OUT_DEVICE, (U64(device_id),)).await.map_err(KvErr::Vk)?;
      Ok(val.get())
    }
    async fn iam_signed_sign_out_uid(&self, uid: u64) -> Result<u64, KvErr> {
      let val: U64 = self.0.call_arg(IAM_SIGNED_SIGN_OUT_UID, (U64(uid),)).await.map_err(KvErr::Vk)?;
      Ok(val.get())
    }
    async fn iam_signed_uid_li(&self, device_id: u64) -> Result<Vec<(u64, u64)>, KvErr> {
      let row_li: Vec<(U64, U64)> = self.0.call_arg(IAM_SIGNED_UID_LI, (U64(device_id),)).await.map_err(KvErr::Vk)?;
      Ok(row_li.into_iter().map(|(c0, c1)| (c0.get(), c1.get())).collect())
    }
  }

  impl IamUidRaw for KvRaw {
    async fn iam_uid_add(&self, name: &str) -> Result<u64, KvErr> {
      let val: U64 = self.0.call_arg(IAM_UID_ADD, (name,)).await.map_err(KvErr::Vk)?;
      Ok(val.get())
    }
    async fn iam_uid_get(&self, uid: u64) -> Result<Option<(u64, String)>, KvErr> {
      let OptRow(row): OptRow<(U64, String)> = self.0.call_arg(IAM_UID_GET, (U64(uid),)).await.map_err(KvErr::Vk)?;
      Ok(row.map(|(c0, c1)| (c0.get(), c1)))
    }
    async fn iam_uid_rename(&self, uid: u64, name: &str) -> Result<bool, KvErr> {
      self.0.call_arg(IAM_UID_RENAME, (U64(uid), name)).await.map_err(KvErr::Vk)
    }
  }

  impl MigRaw for KvRaw {
    async fn mig_latest(&self, scope: u8) -> Result<Option<u32>, KvErr> {
      let val: Option<U32> = self.0.call_arg(MIG_LATEST, (U8(scope),)).await.map_err(KvErr::Vk)?;
      Ok(val.map(U32::get))
    }
    async fn mig_record(&self, scope: u8, ver: u32) -> Result<(), KvErr> {
      self.0.call_arg(MIG_RECORD, (U8(scope), U32(ver))).await.map_err(KvErr::Vk)
    }
  }

  impl OrgRaw for KvRaw {
    async fn org_joined(&self, uid: u64, after: Option<OrgJoinedCursor>, limit: u32) -> Result<Page<(u64,), OrgJoinedCursor>, KvErr> {
      type KvPage = (Vec<(U64,)>, Option<U64>);
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(KvErr::Limit("LIMIT exceeds max_limit"));
      }
      let (raw_li, raw_next): KvPage = match after {
        None => self.0.call_arg(ORG_JOINED, (U64(uid), U8(0), U32(limit))).await.map_err(KvErr::Vk)?,
        Some(cur) => self.0.call_arg(ORG_JOINED, (U64(uid), U8(1), U32(limit), U64(cur))).await.map_err(KvErr::Vk)?,
      };
      Ok(Page {
        row_li: raw_li.into_iter().map(|(c0,)| (c0.get(),)).collect(),
        next: raw_next.map(|v| v.get()),
      })
    }
    async fn org_owned(&self, uid: u64, after: Option<OrgOwnedCursor>, limit: u32) -> Result<Page<(u64, String), OrgOwnedCursor>, KvErr> {
      type KvPage = (Vec<(U64, String)>, Option<U64>);
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(KvErr::Limit("LIMIT exceeds max_limit"));
      }
      let (raw_li, raw_next): KvPage = match after {
        None => self.0.call_arg(ORG_OWNED, (U64(uid), U8(0), U32(limit))).await.map_err(KvErr::Vk)?,
        Some(cur) => self.0.call_arg(ORG_OWNED, (U64(uid), U8(1), U32(limit), U64(cur))).await.map_err(KvErr::Vk)?,
      };
      Ok(Page {
        row_li: raw_li.into_iter().map(|(c0, c1)| (c0.get(), c1)).collect(),
        next: raw_next.map(|v| v.get()),
      })
    }
  }

  impl OrgProjectRaw for KvRaw {
    async fn org_project_bind(&self, arg: OrgProjectBindArg<'_>) -> Result<Option<u64>, KvErr> {
let OrgProjectBindArg {actor,org_id,project_id,origin,engine,db_id,ref_set,ref_id,} = arg;
      let val: Option<U64> = self.0.call_arg(ORG_PROJECT_BIND, (U64(actor), U64(org_id), U64(project_id), U64(origin), engine, U64(db_id), U8(ref_set), U64(ref_id))).await.map_err(KvErr::Vk)?;
      Ok(val.map(U64::get))
    }
    async fn org_project_cap(&self, project_id: u64) -> Result<Option<u64>, KvErr> {
      let val: Option<U64> = self.0.call_arg(ORG_PROJECT_CAP, (U64(project_id),)).await.map_err(KvErr::Vk)?;
      Ok(val.map(U64::get))
    }
    async fn org_project_claim(&self, actor: u64, org_id: u64, project_id: u64, ticket_id: u64, previous: u64, member_id: u64) -> Result<bool, KvErr> {
      self.0.call_arg(ORG_PROJECT_CLAIM, (U64(actor), U64(org_id), U64(project_id), U64(ticket_id), U64(previous), U64(member_id))).await.map_err(KvErr::Vk)
    }
    async fn org_project_clear_cap(&self, actor: u64, project_id: u64) -> Result<bool, KvErr> {
      self.0.call_arg(ORG_PROJECT_CLEAR_CAP, (U64(actor), U64(project_id))).await.map_err(KvErr::Vk)
    }
    async fn org_project_db_li(&self, project_id: u64, after: Option<OrgProjectDbLiCursor>, limit: u32) -> Result<Page<OrgProjectDbLiRow, OrgProjectDbLiCursor>, KvErr> {
      type KvPage = (Vec<OrgProjectDbLiKvRow>, Option<U64>);
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(KvErr::Limit("LIMIT exceeds max_limit"));
      }
      let (raw_li, raw_next): KvPage = match after {
        None => self.0.call_arg(ORG_PROJECT_DB_LI, (U64(project_id), U8(0), U32(limit))).await.map_err(KvErr::Vk)?,
        Some(cur) => self.0.call_arg(ORG_PROJECT_DB_LI, (U64(project_id), U8(1), U32(limit), U64(cur))).await.map_err(KvErr::Vk)?,
      };
      Ok(Page {
        row_li: raw_li.into_iter().map(|(c0, c1, c2, c3)| (c0.get(), c1.get(), c2, c3.get())).collect(),
        next: raw_next.map(|v| v.get()),
      })
    }
    async fn org_project_ensure(&self, org_id: u64, uid: u64, name: &str) -> Result<Option<u64>, KvErr> {
      let val: Option<U64> = self.0.call_arg(ORG_PROJECT_ENSURE, (U64(org_id), U64(uid), name)).await.map_err(KvErr::Vk)?;
      Ok(val.map(U64::get))
    }
    async fn org_project_finish(&self, arg: OrgProjectFinishArg<'_>) -> Result<Option<u64>, KvErr> {
let OrgProjectFinishArg {actor,org_id,project_id,member_id,ticket_id,origin,engine,db_id,ref_set,ref_id,first_period,from_s,until_s,} = arg;
      let val: Option<U64> = self.0.call_arg(ORG_PROJECT_FINISH, (U64(actor), U64(org_id), U64(project_id), U64(member_id), U64(ticket_id), U64(origin), engine, U64(db_id), U8(ref_set), U64(ref_id), U32(first_period), U64(from_s), U64(until_s))).await.map_err(KvErr::Vk)?;
      Ok(val.map(U64::get))
    }
    async fn org_project_get(&self, project_id: u64) -> Result<Option<OrgProjectGetRow>, KvErr> {
      let OptRow(row): OptRow<OrgProjectGetKvRow> = self.0.call_arg(ORG_PROJECT_GET, (U64(project_id),)).await.map_err(KvErr::Vk)?;
      Ok(row.map(|(c0, c1, c2)| (c0.get(), c1.get(), c2)))
    }
    async fn org_project_granted(&self, member_id: u64, after: Option<OrgProjectGrantedCursor>, limit: u32) -> Result<Page<(u64, u8), OrgProjectGrantedCursor>, KvErr> {
      type KvPage = (Vec<(U64, U8)>, Option<U64>);
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(KvErr::Limit("LIMIT exceeds max_limit"));
      }
      let (raw_li, raw_next): KvPage = match after {
        None => self.0.call_arg(ORG_PROJECT_GRANTED, (U64(member_id), U8(0), U32(limit))).await.map_err(KvErr::Vk)?,
        Some(cur) => self.0.call_arg(ORG_PROJECT_GRANTED, (U64(member_id), U8(1), U32(limit), U64(cur))).await.map_err(KvErr::Vk)?,
      };
      Ok(Page {
        row_li: raw_li.into_iter().map(|(c0, c1)| (c0.get(), c1.get())).collect(),
        next: raw_next.map(|v| v.get()),
      })
    }
    async fn org_project_join_org(&self, actor: u64, org_id: u64, uid: u64, role: u8) -> Result<Option<u64>, KvErr> {
      let val: Option<U64> = self.0.call_arg(ORG_PROJECT_JOIN_ORG, (U64(actor), U64(org_id), U64(uid), U8(role))).await.map_err(KvErr::Vk)?;
      Ok(val.map(U64::get))
    }
    async fn org_project_leave_org(&self, actor: u64, org_id: u64, uid: u64) -> Result<bool, KvErr> {
      self.0.call_arg(ORG_PROJECT_LEAVE_ORG, (U64(actor), U64(org_id), U64(uid))).await.map_err(KvErr::Vk)
    }
    async fn org_project_li(&self, org_id: u64, after: Option<OrgProjectLiCursor>, limit: u32) -> Result<Page<(u64, String), OrgProjectLiCursor>, KvErr> {
      type KvPage = (Vec<(U64, String)>, Option<U64>);
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(KvErr::Limit("LIMIT exceeds max_limit"));
      }
      let (raw_li, raw_next): KvPage = match after {
        None => self.0.call_arg(ORG_PROJECT_LI, (U64(org_id), U8(0), U32(limit))).await.map_err(KvErr::Vk)?,
        Some(cur) => self.0.call_arg(ORG_PROJECT_LI, (U64(org_id), U8(1), U32(limit), U64(cur))).await.map_err(KvErr::Vk)?,
      };
      Ok(Page {
        row_li: raw_li.into_iter().map(|(c0, c1)| (c0.get(), c1)).collect(),
        next: raw_next.map(|v| v.get()),
      })
    }
    async fn org_project_member(&self, org_id: u64, uid: u64) -> Result<Option<(u64, u8)>, KvErr> {
      let OptRow(row): OptRow<(U64, U8)> = self.0.call_arg(ORG_PROJECT_MEMBER, (U64(org_id), U64(uid))).await.map_err(KvErr::Vk)?;
      Ok(row.map(|(c0, c1)| (c0.get(), c1.get())))
    }
    async fn org_project_open(&self, app: &str, customer: &str, uid: u64, name: &str) -> Result<Option<(u64, u64)>, KvErr> {
      let OptRow(row): OptRow<(U64, U64)> = self.0.call_arg(ORG_PROJECT_OPEN, (app, customer, U64(uid), name)).await.map_err(KvErr::Vk)?;
      Ok(row.map(|(c0, c1)| (c0.get(), c1.get())))
    }
    async fn org_project_org(&self, org_id: u64) -> Result<Option<(u64, String)>, KvErr> {
      let OptRow(row): OptRow<(U64, String)> = self.0.call_arg(ORG_PROJECT_ORG, (U64(org_id),)).await.map_err(KvErr::Vk)?;
      Ok(row.map(|(c0, c1)| (c0.get(), c1)))
    }
    async fn org_project_pending(&self, actor: u64, org_id: u64, project_id: u64, after: Option<OrgProjectPendingCursor>, limit: u32) -> Result<Page<OrgProjectPendingRow, OrgProjectPendingCursor>, KvErr> {
      type KvPage = (Vec<OrgProjectPendingKvRow>, Option<U64>);
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(KvErr::Limit("LIMIT exceeds max_limit"));
      }
      let (raw_li, raw_next): KvPage = match after {
        None => self.0.call_arg(ORG_PROJECT_PENDING, (U64(actor), U64(org_id), U64(project_id), U8(0), U32(limit))).await.map_err(KvErr::Vk)?,
        Some(cur) => self.0.call_arg(ORG_PROJECT_PENDING, (U64(actor), U64(org_id), U64(project_id), U8(1), U32(limit), U64(cur))).await.map_err(KvErr::Vk)?,
      };
      Ok(Page {
        row_li: raw_li.into_iter().map(|(c0, c1, c2, c3, c4, c5, c6, c7)| (c0.get(), c1.get(), c2.get(), c3.get(), c4, c5, c6.get(), c7.get())).collect(),
        next: raw_next.map(|v| v.get()),
      })
    }
    async fn org_project_request(&self, arg: OrgProjectRequestArg<'_>) -> Result<Option<u64>, KvErr> {
let OrgProjectRequestArg {actor,org_id,project_id,member_id,request_id,origin,engine,name,ref_set,ref_id,} = arg;
      let val: Option<U64> = self.0.call_arg(ORG_PROJECT_REQUEST, (U64(actor), U64(org_id), U64(project_id), U64(member_id), U64(request_id), U64(origin), engine, name, U8(ref_set), U64(ref_id))).await.map_err(KvErr::Vk)?;
      Ok(val.map(U64::get))
    }
    async fn org_project_resolve(&self, origin: u64, engine: &str, db_id: u64) -> Result<Option<(u64, u64)>, KvErr> {
      let OptRow(row): OptRow<(U64, U64)> = self.0.call_arg(ORG_PROJECT_RESOLVE, (U64(origin), engine, U64(db_id))).await.map_err(KvErr::Vk)?;
      Ok(row.map(|(c0, c1)| (c0.get(), c1.get())))
    }
    async fn org_project_revoke(&self, actor: u64, uid: u64, org_id: u64, project_id: u64, member_id: u64) -> Result<bool, KvErr> {
      self.0.call_arg(ORG_PROJECT_REVOKE, (U64(actor), U64(uid), U64(org_id), U64(project_id), U64(member_id))).await.map_err(KvErr::Vk)
    }
    async fn org_project_role(&self, project_id: u64, member_id: u64) -> Result<Option<u8>, KvErr> {
      let val: Option<U8> = self.0.call_arg(ORG_PROJECT_ROLE, (U64(project_id), U64(member_id))).await.map_err(KvErr::Vk)?;
      Ok(val.map(U8::get))
    }
    async fn org_project_roster(&self, actor: u64, org_id: u64, after: Option<OrgProjectRosterCursor>, limit: u32) -> Result<Page<OrgProjectRosterRow, OrgProjectRosterCursor>, KvErr> {
      type KvPage = (Vec<OrgProjectRosterKvRow>, Option<U64>);
      if limit == 0 {
        return Ok(Page::empty());
      }
      if limit > 1000 {
        return Err(KvErr::Limit("LIMIT exceeds max_limit"));
      }
      let (raw_li, raw_next): KvPage = match after {
        None => self.0.call_arg(ORG_PROJECT_ROSTER, (U64(actor), U64(org_id), U8(0), U32(limit))).await.map_err(KvErr::Vk)?,
        Some(cur) => self.0.call_arg(ORG_PROJECT_ROSTER, (U64(actor), U64(org_id), U8(1), U32(limit), U64(cur))).await.map_err(KvErr::Vk)?,
      };
      Ok(Page {
        row_li: raw_li.into_iter().map(|(c0, c1, c2, c3, c4)| (c0.get(), c1.get(), c2.get(), c3, c4.get())).collect(),
        next: raw_next.map(|v| v.get()),
      })
    }
    async fn org_project_set_cap(&self, actor: u64, project_id: u64, cap_minor: u64) -> Result<bool, KvErr> {
      self.0.call_arg(ORG_PROJECT_SET_CAP, (U64(actor), U64(project_id), U64(cap_minor))).await.map_err(KvErr::Vk)
    }
    async fn org_project_set_role(&self, actor: u64, uid: u64, org_id: u64, project_id: u64, member_id: u64, role: u8) -> Result<bool, KvErr> {
      self.0.call_arg(ORG_PROJECT_SET_ROLE, (U64(actor), U64(uid), U64(org_id), U64(project_id), U64(member_id), U8(role))).await.map_err(KvErr::Vk)
    }
    async fn org_project_ticket(&self, actor: u64, org_id: u64, project_id: u64, member_id: u64, request_id: u64) -> Result<Option<OrgProjectTicketRow>, KvErr> {
      let OptRow(row): OptRow<OrgProjectTicketKvRow> = self.0.call_arg(ORG_PROJECT_TICKET, (U64(actor), U64(org_id), U64(project_id), U64(member_id), U64(request_id))).await.map_err(KvErr::Vk)?;
      Ok(row.map(|(c0, c1, c2, c3, c4, c5, c6, c7)| (c0.get(), c1.get(), c2, c3, c4.get(), c5.get(), c6.get(), c7.get())))
    }
  }

  impl ReportRaw for KvRaw {
    async fn report_bind(&self, site_id: u64, org_id: u64) -> Result<Option<u64>, KvErr> {
      let val: Option<U64> = self.0.call_arg(REPORT_BIND, (U64(site_id), U64(org_id))).await.map_err(KvErr::Vk)?;
      Ok(val.map(U64::get))
    }
    async fn report_get(&self, period: u32) -> Result<Option<ReportGetRow>, KvErr> {
      let OptRow(row): OptRow<ReportGetKvRow> = self.0.call_arg(REPORT_GET, (U32(period),)).await.map_err(KvErr::Vk)?;
      Ok(row.map(|(c0, c1, c2, c3, c4, c5, c6)| (c0.get(), c1.get(), c2.get(), c3.get(), c4.get(), c5.get(), c6)))
    }
    async fn report_owner(&self) -> Result<Option<(u64, u64)>, KvErr> {
      let OptRow(row): OptRow<(U64, U64)> = self.0.call_arg(REPORT_OWNER, ()).await.map_err(KvErr::Vk)?;
      Ok(row.map(|(c0, c1)| (c0.get(), c1.get())))
    }
    async fn report_publish(&self, arg: ReportPublishArg<'_>) -> Result<Option<u64>, KvErr> {
let ReportPublishArg {site_id,org_id,period,statement_id,end_ms,cpu_us,live_byte,byte_day,amount_minor,currency,} = arg;
      let val: Option<U64> = self.0.call_arg(REPORT_PUBLISH, (U64(site_id), U64(org_id), U32(period), U64(statement_id), U64(end_ms), U128(cpu_us), U64(live_byte), U128(byte_day), U128(amount_minor), currency)).await.map_err(KvErr::Vk)?;
      Ok(val.map(U64::get))
    }
  }

  impl SiteRaw for KvRaw {
    async fn close(self) -> Result<(), KvErr> {
      self.0.close().await.map_err(KvErr::Vk)
    }
  }
}

#[cfg(any(feature = "pg", feature = "kv"))]
mod any_impl {
  use std::net::IpAddr;
  use base0_trait::stream::Page;
  use super::*;
  use crate::any::{AnyRaw, DbErr};

  macro_rules! dispatch_any {
    ($self:expr, $r:ident => $call:expr) => {
      match $self {
        #[cfg(feature = "pg")]
        AnyRaw::Pg($r) => $call.await.map_err(DbErr::Pg),
        #[cfg(all(feature = "pg", feature = "peer"))]
        AnyRaw::PgPeer($r) => $call.await.map_err(DbErr::Pg),
        #[cfg(feature = "kv")]
        AnyRaw::Kv($r) => $call.await.map_err(DbErr::Kv),
      }
    };
  }

  impl RawErr for AnyRaw {
    type Err = DbErr;
  }

  impl AuditLogRaw for AnyRaw {
    async fn audit_log_action_id(&self, name: &str) -> Result<u64, DbErr> {
      dispatch_any!(self, r => r.audit_log_action_id(name))
    }
    async fn audit_log_add(&self, uid: u64, device_id: u64, action: &str, op_id: u64, ip: Option<IpAddr>, val: &[u8]) -> Result<u64, DbErr> {
      dispatch_any!(self, r => r.audit_log_add(uid, device_id, action, op_id, ip, val))
    }
    async fn audit_log_by_action(&self, action: &str, after: Option<AuditLogByActionCursor>, limit: u32) -> Result<Page<AuditLogByActionRow, AuditLogByActionCursor>, DbErr> {
      dispatch_any!(self, r => r.audit_log_by_action(action, after, limit))
    }
    async fn audit_log_by_device(&self, device_id: u64, after: Option<AuditLogByDeviceCursor>, limit: u32) -> Result<Page<AuditLogByDeviceRow, AuditLogByDeviceCursor>, DbErr> {
      dispatch_any!(self, r => r.audit_log_by_device(device_id, after, limit))
    }
    async fn audit_log_by_ip(&self, ip: Option<IpAddr>, after: Option<AuditLogByIpCursor>, limit: u32) -> Result<Page<AuditLogByIpRow, AuditLogByIpCursor>, DbErr> {
      dispatch_any!(self, r => r.audit_log_by_ip(ip, after, limit))
    }
    async fn audit_log_by_op(&self, op_id: u64, after: Option<AuditLogByOpCursor>, limit: u32) -> Result<Page<AuditLogByOpRow, AuditLogByOpCursor>, DbErr> {
      dispatch_any!(self, r => r.audit_log_by_op(op_id, after, limit))
    }
    async fn audit_log_by_uid(&self, uid: u64, after: Option<AuditLogByUidCursor>, limit: u32) -> Result<Page<AuditLogByUidRow, AuditLogByUidCursor>, DbErr> {
      dispatch_any!(self, r => r.audit_log_by_uid(uid, after, limit))
    }
    async fn audit_log_purge_before(&self, before_ts: u64, limit: i64) -> Result<u64, DbErr> {
      dispatch_any!(self, r => r.audit_log_purge_before(before_ts, limit))
    }
  }

  impl BillRaw for AnyRaw {
    async fn bill_access(&self, actor: u64, org_id: u64, project_id: u64) -> Result<bool, DbErr> {
      dispatch_any!(self, r => r.bill_access(actor, org_id, project_id))
    }
    async fn bill_by_org(&self, actor: u64, period: u32, org_id: u64, after: Option<BillByOrgCursor>, limit: u32) -> Result<Page<BillByOrgRow, BillByOrgCursor>, DbErr> {
      dispatch_any!(self, r => r.bill_by_org(actor, period, org_id, after, limit))
    }
    async fn bill_by_project(&self, actor: u64, period: u32, project_id: u64, org_id: u64, after: Option<BillByProjectCursor>, limit: u32) -> Result<Page<BillByProjectRow, BillByProjectCursor>, DbErr> {
      dispatch_any!(self, r => r.bill_by_project(actor, period, project_id, org_id, after, limit))
    }
    async fn bill_close(&self, arg: BillCloseArg<'_>) -> Result<Option<u64>, DbErr> {
      dispatch_any!(self, r => r.bill_close(arg))
    }
    async fn bill_current(&self, org_id: u64, period: u32) -> Result<Option<BillCurrentRow>, DbErr> {
      dispatch_any!(self, r => r.bill_current(org_id, period))
    }
    async fn bill_estimate(&self, org_id: u64, period: u32, as_of_ms: u64, amount_minor: u128, last_id: u64, binding_id: u64) -> Result<bool, DbErr> {
      dispatch_any!(self, r => r.bill_estimate(org_id, period, as_of_ms, amount_minor, last_id, binding_id))
    }
    async fn bill_export(&self, arg: BillExportArg<'_>) -> Result<Option<BillExportRow>, DbErr> {
      dispatch_any!(self, r => r.bill_export(arg))
    }
    async fn bill_get(&self, period: u32, origin: u64, engine: &str, db_id: u64) -> Result<Option<BillGetRow>, DbErr> {
      dispatch_any!(self, r => r.bill_get(period, origin, engine, db_id))
    }
    async fn bill_history(&self, actor: u64, org_id: u64, after: Option<BillHistoryCursor>, limit: u32) -> Result<Page<BillHistoryRow, BillHistoryCursor>, DbErr> {
      dispatch_any!(self, r => r.bill_history(actor, org_id, after, limit))
    }
    async fn bill_inventory(&self, org_id: u64, period: u32, after: Option<BillInventoryCursor>, limit: u32) -> Result<Page<BillInventoryRow, BillInventoryCursor>, DbErr> {
      dispatch_any!(self, r => r.bill_inventory(org_id, period, after, limit))
    }
    async fn bill_loss_get(&self, actor: u64, org_id: u64, channel_id: u64, paid_code: &str) -> Result<Option<(u32,)>, DbErr> {
      dispatch_any!(self, r => r.bill_loss_get(actor, org_id, channel_id, paid_code))
    }
    async fn bill_loss_li(&self, actor: u64, org_id: u64, channel_id: u64) -> Result<Vec<BillLossLiRow>, DbErr> {
      dispatch_any!(self, r => r.bill_loss_li(actor, org_id, channel_id))
    }
    async fn bill_loss_set(&self, actor: u64, org_id: u64, channel_id: u64, paid_code: &str, loss_ppm: u32) -> Result<Option<u64>, DbErr> {
      dispatch_any!(self, r => r.bill_loss_set(actor, org_id, channel_id, paid_code, loss_ppm))
    }
    async fn bill_meter_page(&self, period: u32, org_id: u64, after: Option<BillMeterPageCursor>, limit: u32) -> Result<Page<BillMeterPageRow, BillMeterPageCursor>, DbErr> {
      dispatch_any!(self, r => r.bill_meter_page(period, org_id, after, limit))
    }
    async fn bill_policy_get(&self, org_id: u64, period: u32) -> Result<Option<BillPolicyGetRow>, DbErr> {
      dispatch_any!(self, r => r.bill_policy_get(org_id, period))
    }
    async fn bill_policy_limit(&self, actor: u64, org_id: u64, period: u32, limited: u8, cap_minor: u64) -> Result<bool, DbErr> {
      dispatch_any!(self, r => r.bill_policy_limit(actor, org_id, period, limited, cap_minor))
    }
    async fn bill_policy_open(&self, arg: BillPolicyOpenArg<'_>) -> Result<Option<u64>, DbErr> {
      dispatch_any!(self, r => r.bill_policy_open(arg))
    }
    async fn bill_price_add(&self, org_id: u64, period: u32, policy_id: u64, product: &str, cpu_million_ms_minor: u64, gb_month_minor: u64) -> Result<Option<u64>, DbErr> {
      dispatch_any!(self, r => r.bill_price_add(org_id, period, policy_id, product, cpu_million_ms_minor, gb_month_minor))
    }
    async fn bill_price_get(&self, policy_id: u64, category: u8, product: &str) -> Result<Option<(u64, u64)>, DbErr> {
      dispatch_any!(self, r => r.bill_price_get(policy_id, category, product))
    }
    async fn bill_receipt_add(&self, arg: BillReceiptAddArg<'_>) -> Result<Option<u64>, DbErr> {
      dispatch_any!(self, r => r.bill_receipt_add(arg))
    }
    async fn bill_receipt_li(&self, actor: u64, org_id: u64, before_id: u64) -> Result<Vec<BillReceiptLiRow>, DbErr> {
      dispatch_any!(self, r => r.bill_receipt_li(actor, org_id, before_id))
    }
    async fn bill_record(&self, arg: BillRecordArg<'_>) -> Result<Option<u64>, DbErr> {
      dispatch_any!(self, r => r.bill_record(arg))
    }
    async fn bill_schedule(&self, arg: BillScheduleArg<'_>) -> Result<Option<u64>, DbErr> {
      dispatch_any!(self, r => r.bill_schedule(arg))
    }
    async fn bill_share_add(&self, arg: BillShareAddArg) -> Result<Option<u64>, DbErr> {
      dispatch_any!(self, r => r.bill_share_add(arg))
    }
    async fn bill_share_page(&self, usage_id: u64, as_of_ms: u64, after: Option<BillSharePageCursor>, limit: u32) -> Result<Page<BillSharePageRow, BillSharePageCursor>, DbErr> {
      dispatch_any!(self, r => r.bill_share_page(usage_id, as_of_ms, after, limit))
    }
    async fn bill_spend(&self, actor: u64, period: u32, after: Option<BillSpendCursor>, limit: u32) -> Result<Page<BillSpendRow, BillSpendCursor>, DbErr> {
      dispatch_any!(self, r => r.bill_spend(actor, period, after, limit))
    }
    async fn bill_statement(&self, actor: u64, org_id: u64, period: u32) -> Result<Option<BillStatementRow>, DbErr> {
      dispatch_any!(self, r => r.bill_statement(actor, org_id, period))
    }
    async fn bill_tail(&self, org_id: u64, period: u32) -> Result<Option<u64>, DbErr> {
      dispatch_any!(self, r => r.bill_tail(org_id, period))
    }
  }

  impl BillChannelRaw for AnyRaw {
    async fn bill_channel_add(&self, merchant_ref: &str, label: &str) -> Result<Option<u64>, DbErr> {
      dispatch_any!(self, r => r.bill_channel_add(merchant_ref, label))
    }
    async fn bill_channel_currency_set(&self, channel_id: u64, paid_code: &str, enabled: u8) -> Result<Option<u64>, DbErr> {
      dispatch_any!(self, r => r.bill_channel_currency_set(channel_id, paid_code, enabled))
    }
    async fn bill_channel_get(&self, id: u64) -> Result<Option<(String, u8)>, DbErr> {
      dispatch_any!(self, r => r.bill_channel_get(id))
    }
    async fn bill_channel_li(&self, after: Option<BillChannelLiCursor>, limit: u32) -> Result<Page<BillChannelLiRow, BillChannelLiCursor>, DbErr> {
      dispatch_any!(self, r => r.bill_channel_li(after, limit))
    }
    async fn bill_channel_set(&self, id: u64, label: &str, enabled: u8) -> Result<bool, DbErr> {
      dispatch_any!(self, r => r.bill_channel_set(id, label, enabled))
    }
  }

  impl BillMethodRaw for AnyRaw {
    async fn bill_method_add(&self, actor: u64, channel_id: u64, vault_ref: &str, label: &str) -> Result<Option<u64>, DbErr> {
      dispatch_any!(self, r => r.bill_method_add(actor, channel_id, vault_ref, label))
    }
    async fn bill_method_approve(&self, actor: u64, org_id: u64, id: u64, priority: u32) -> Result<bool, DbErr> {
      dispatch_any!(self, r => r.bill_method_approve(actor, org_id, id, priority))
    }
    async fn bill_method_check(&self, org_id: u64, id: u64, currency: &str, amount_minor: u64) -> Result<Option<BillMethodCheckRow>, DbErr> {
      dispatch_any!(self, r => r.bill_method_check(org_id, id, currency, amount_minor))
    }
    async fn bill_method_detach(&self, actor: u64, method_id: u64) -> Result<bool, DbErr> {
      dispatch_any!(self, r => r.bill_method_detach(actor, method_id))
    }
    async fn bill_method_li(&self, actor: u64, after: Option<BillMethodLiCursor>, limit: u32) -> Result<Page<BillMethodLiRow, BillMethodLiCursor>, DbErr> {
      dispatch_any!(self, r => r.bill_method_li(actor, after, limit))
    }
    async fn bill_method_linked(&self, actor: u64, method_id: u64, after: Option<BillMethodLinkedCursor>, limit: u32) -> Result<Page<BillMethodLinkedRow, BillMethodLinkedCursor>, DbErr> {
      dispatch_any!(self, r => r.bill_method_linked(actor, method_id, after, limit))
    }
    async fn bill_method_offer(&self, actor: u64, org_id: u64, method_id: u64, member_id: u64, currency: &str, cap_minor: u64) -> Result<Option<u64>, DbErr> {
      dispatch_any!(self, r => r.bill_method_offer(actor, org_id, method_id, member_id, currency, cap_minor))
    }
    async fn bill_method_queue(&self, actor: u64, org_id: u64, after: Option<BillMethodQueueCursor>, limit: u32) -> Result<Page<BillMethodQueueRow, BillMethodQueueCursor>, DbErr> {
      dispatch_any!(self, r => r.bill_method_queue(actor, org_id, after, limit))
    }
    async fn bill_method_revoke(&self, actor: u64, org_id: u64, id: u64) -> Result<bool, DbErr> {
      dispatch_any!(self, r => r.bill_method_revoke(actor, org_id, id))
    }
  }

  impl FxRaw for AnyRaw {
    async fn fx_add(&self, arg: FxAddArg<'_>) -> Result<Option<u64>, DbErr> {
      dispatch_any!(self, r => r.fx_add(arg))
    }
    async fn fx_at(&self, base_id: u64, quote_id: u64, now_ms: u64) -> Result<Option<FxAtRow>, DbErr> {
      dispatch_any!(self, r => r.fx_at(base_id, quote_id, now_ms))
    }
    async fn fx_currency_disable(&self, id: u64) -> Result<bool, DbErr> {
      dispatch_any!(self, r => r.fx_currency_disable(id))
    }
    async fn fx_currency_enable(&self, id: u64) -> Result<bool, DbErr> {
      dispatch_any!(self, r => r.fx_currency_enable(id))
    }
    async fn fx_currency_get(&self, code: &str) -> Result<Option<FxCurrencyGetRow>, DbErr> {
      dispatch_any!(self, r => r.fx_currency_get(code))
    }
    async fn fx_currency_li(&self) -> Result<Vec<FxCurrencyLiRow>, DbErr> {
      dispatch_any!(self, r => r.fx_currency_li())
    }
    async fn fx_currency_seed(&self) -> Result<(), DbErr> {
      dispatch_any!(self, r => r.fx_currency_seed())
    }
    async fn fx_get(&self, id: u64) -> Result<Option<FxGetRow>, DbErr> {
      dispatch_any!(self, r => r.fx_get(id))
    }
    async fn fx_history(&self, base_id: u64, quote_id: u64, before_ms: u64) -> Result<Vec<FxHistoryRow>, DbErr> {
      dispatch_any!(self, r => r.fx_history(base_id, quote_id, before_ms))
    }
  }

  impl IamAdminRaw for AnyRaw {
    async fn iam_admin_li(&self) -> Result<Vec<IamAdminLiRow>, DbErr> {
      dispatch_any!(self, r => r.iam_admin_li())
    }
    async fn iam_admin_rm(&self, uid: u64) -> Result<bool, DbErr> {
      dispatch_any!(self, r => r.iam_admin_rm(uid))
    }
    async fn iam_admin_role(&self, uid: u64) -> Result<Option<u8>, DbErr> {
      dispatch_any!(self, r => r.iam_admin_role(uid))
    }
    async fn iam_admin_set(&self, uid: u64, op_id: u64, role: u8) -> Result<(), DbErr> {
      dispatch_any!(self, r => r.iam_admin_set(uid, op_id, role))
    }
  }

  impl IamAgentRaw for AnyRaw {
    async fn iam_agent_get(&self, id: u64) -> Result<Option<String>, DbErr> {
      dispatch_any!(self, r => r.iam_agent_get(id))
    }
    async fn iam_agent_id_by_hash(&self, hash: u128) -> Result<Option<u64>, DbErr> {
      dispatch_any!(self, r => r.iam_agent_id_by_hash(hash))
    }
    async fn iam_agent_intern(&self, hash: u128, val: &str) -> Result<u64, DbErr> {
      dispatch_any!(self, r => r.iam_agent_intern(hash, val))
    }
  }

  impl IamDeviceRaw for AnyRaw {
    async fn iam_device_add(&self, agent_id: u64, token: &[u8]) -> Result<u64, DbErr> {
      dispatch_any!(self, r => r.iam_device_add(agent_id, token))
    }
    async fn iam_device_by_token(&self, token: &[u8]) -> Result<Option<(u64, u64)>, DbErr> {
      dispatch_any!(self, r => r.iam_device_by_token(token))
    }
    async fn iam_device_rm(&self, device_id: u64) -> Result<bool, DbErr> {
      dispatch_any!(self, r => r.iam_device_rm(device_id))
    }
    async fn iam_device_set_agent(&self, device_id: u64, agent_id: u64) -> Result<bool, DbErr> {
      dispatch_any!(self, r => r.iam_device_set_agent(device_id, agent_id))
    }
  }

  impl IamMailRaw for AnyRaw {
    async fn iam_mail_bind(&self, uid: u64, host: &str, prefix: &str) -> Result<Option<u64>, DbErr> {
      dispatch_any!(self, r => r.iam_mail_bind(uid, host, prefix))
    }
    async fn iam_mail_intern(&self, host: &str, prefix: &str) -> Result<u64, DbErr> {
      dispatch_any!(self, r => r.iam_mail_intern(host, prefix))
    }
    async fn iam_mail_li(&self, uid: u64) -> Result<Vec<IamMailLiRow>, DbErr> {
      dispatch_any!(self, r => r.iam_mail_li(uid))
    }
    async fn iam_mail_primary(&self, uid: u64) -> Result<Option<IamMailPrimaryRow>, DbErr> {
      dispatch_any!(self, r => r.iam_mail_primary(uid))
    }
    async fn iam_mail_set_primary(&self, uid: u64, mail_id: u64) -> Result<bool, DbErr> {
      dispatch_any!(self, r => r.iam_mail_set_primary(uid, mail_id))
    }
    async fn iam_mail_uid_by_addr(&self, host: &str, prefix: &str) -> Result<Option<u64>, DbErr> {
      dispatch_any!(self, r => r.iam_mail_uid_by_addr(host, prefix))
    }
    async fn iam_mail_unbind(&self, uid: u64, host: &str, prefix: &str) -> Result<bool, DbErr> {
      dispatch_any!(self, r => r.iam_mail_unbind(uid, host, prefix))
    }
  }

  impl IamSignedRaw for AnyRaw {
    async fn iam_signed_cur_uid(&self, device_id: u64) -> Result<Option<u64>, DbErr> {
      dispatch_any!(self, r => r.iam_signed_cur_uid(device_id))
    }
    async fn iam_signed_device_li(&self, uid: u64) -> Result<Vec<(u64, u64)>, DbErr> {
      dispatch_any!(self, r => r.iam_signed_device_li(uid))
    }
    async fn iam_signed_history_uid_li(&self, device_id: u64) -> Result<Vec<u64>, DbErr> {
      dispatch_any!(self, r => r.iam_signed_history_uid_li(device_id))
    }
    async fn iam_signed_sign_in(&self, device_id: u64, uid: u64) -> Result<u64, DbErr> {
      dispatch_any!(self, r => r.iam_signed_sign_in(device_id, uid))
    }
    async fn iam_signed_sign_out(&self, device_id: u64, uid: u64) -> Result<bool, DbErr> {
      dispatch_any!(self, r => r.iam_signed_sign_out(device_id, uid))
    }
    async fn iam_signed_sign_out_device(&self, device_id: u64) -> Result<u64, DbErr> {
      dispatch_any!(self, r => r.iam_signed_sign_out_device(device_id))
    }
    async fn iam_signed_sign_out_uid(&self, uid: u64) -> Result<u64, DbErr> {
      dispatch_any!(self, r => r.iam_signed_sign_out_uid(uid))
    }
    async fn iam_signed_uid_li(&self, device_id: u64) -> Result<Vec<(u64, u64)>, DbErr> {
      dispatch_any!(self, r => r.iam_signed_uid_li(device_id))
    }
  }

  impl IamUidRaw for AnyRaw {
    async fn iam_uid_add(&self, name: &str) -> Result<u64, DbErr> {
      dispatch_any!(self, r => r.iam_uid_add(name))
    }
    async fn iam_uid_get(&self, uid: u64) -> Result<Option<(u64, String)>, DbErr> {
      dispatch_any!(self, r => r.iam_uid_get(uid))
    }
    async fn iam_uid_rename(&self, uid: u64, name: &str) -> Result<bool, DbErr> {
      dispatch_any!(self, r => r.iam_uid_rename(uid, name))
    }
  }

  impl MigRaw for AnyRaw {
    async fn mig_latest(&self, scope: u8) -> Result<Option<u32>, DbErr> {
      dispatch_any!(self, r => r.mig_latest(scope))
    }
    async fn mig_record(&self, scope: u8, ver: u32) -> Result<(), DbErr> {
      dispatch_any!(self, r => r.mig_record(scope, ver))
    }
  }

  impl OrgRaw for AnyRaw {
    async fn org_joined(&self, uid: u64, after: Option<OrgJoinedCursor>, limit: u32) -> Result<Page<(u64,), OrgJoinedCursor>, DbErr> {
      dispatch_any!(self, r => r.org_joined(uid, after, limit))
    }
    async fn org_owned(&self, uid: u64, after: Option<OrgOwnedCursor>, limit: u32) -> Result<Page<(u64, String), OrgOwnedCursor>, DbErr> {
      dispatch_any!(self, r => r.org_owned(uid, after, limit))
    }
  }

  impl OrgProjectRaw for AnyRaw {
    async fn org_project_bind(&self, arg: OrgProjectBindArg<'_>) -> Result<Option<u64>, DbErr> {
      dispatch_any!(self, r => r.org_project_bind(arg))
    }
    async fn org_project_cap(&self, project_id: u64) -> Result<Option<u64>, DbErr> {
      dispatch_any!(self, r => r.org_project_cap(project_id))
    }
    async fn org_project_claim(&self, actor: u64, org_id: u64, project_id: u64, ticket_id: u64, previous: u64, member_id: u64) -> Result<bool, DbErr> {
      dispatch_any!(self, r => r.org_project_claim(actor, org_id, project_id, ticket_id, previous, member_id))
    }
    async fn org_project_clear_cap(&self, actor: u64, project_id: u64) -> Result<bool, DbErr> {
      dispatch_any!(self, r => r.org_project_clear_cap(actor, project_id))
    }
    async fn org_project_db_li(&self, project_id: u64, after: Option<OrgProjectDbLiCursor>, limit: u32) -> Result<Page<OrgProjectDbLiRow, OrgProjectDbLiCursor>, DbErr> {
      dispatch_any!(self, r => r.org_project_db_li(project_id, after, limit))
    }
    async fn org_project_ensure(&self, org_id: u64, uid: u64, name: &str) -> Result<Option<u64>, DbErr> {
      dispatch_any!(self, r => r.org_project_ensure(org_id, uid, name))
    }
    async fn org_project_finish(&self, arg: OrgProjectFinishArg<'_>) -> Result<Option<u64>, DbErr> {
      dispatch_any!(self, r => r.org_project_finish(arg))
    }
    async fn org_project_get(&self, project_id: u64) -> Result<Option<OrgProjectGetRow>, DbErr> {
      dispatch_any!(self, r => r.org_project_get(project_id))
    }
    async fn org_project_granted(&self, member_id: u64, after: Option<OrgProjectGrantedCursor>, limit: u32) -> Result<Page<(u64, u8), OrgProjectGrantedCursor>, DbErr> {
      dispatch_any!(self, r => r.org_project_granted(member_id, after, limit))
    }
    async fn org_project_join_org(&self, actor: u64, org_id: u64, uid: u64, role: u8) -> Result<Option<u64>, DbErr> {
      dispatch_any!(self, r => r.org_project_join_org(actor, org_id, uid, role))
    }
    async fn org_project_leave_org(&self, actor: u64, org_id: u64, uid: u64) -> Result<bool, DbErr> {
      dispatch_any!(self, r => r.org_project_leave_org(actor, org_id, uid))
    }
    async fn org_project_li(&self, org_id: u64, after: Option<OrgProjectLiCursor>, limit: u32) -> Result<Page<(u64, String), OrgProjectLiCursor>, DbErr> {
      dispatch_any!(self, r => r.org_project_li(org_id, after, limit))
    }
    async fn org_project_member(&self, org_id: u64, uid: u64) -> Result<Option<(u64, u8)>, DbErr> {
      dispatch_any!(self, r => r.org_project_member(org_id, uid))
    }
    async fn org_project_open(&self, app: &str, customer: &str, uid: u64, name: &str) -> Result<Option<(u64, u64)>, DbErr> {
      dispatch_any!(self, r => r.org_project_open(app, customer, uid, name))
    }
    async fn org_project_org(&self, org_id: u64) -> Result<Option<(u64, String)>, DbErr> {
      dispatch_any!(self, r => r.org_project_org(org_id))
    }
    async fn org_project_pending(&self, actor: u64, org_id: u64, project_id: u64, after: Option<OrgProjectPendingCursor>, limit: u32) -> Result<Page<OrgProjectPendingRow, OrgProjectPendingCursor>, DbErr> {
      dispatch_any!(self, r => r.org_project_pending(actor, org_id, project_id, after, limit))
    }
    async fn org_project_request(&self, arg: OrgProjectRequestArg<'_>) -> Result<Option<u64>, DbErr> {
      dispatch_any!(self, r => r.org_project_request(arg))
    }
    async fn org_project_resolve(&self, origin: u64, engine: &str, db_id: u64) -> Result<Option<(u64, u64)>, DbErr> {
      dispatch_any!(self, r => r.org_project_resolve(origin, engine, db_id))
    }
    async fn org_project_revoke(&self, actor: u64, uid: u64, org_id: u64, project_id: u64, member_id: u64) -> Result<bool, DbErr> {
      dispatch_any!(self, r => r.org_project_revoke(actor, uid, org_id, project_id, member_id))
    }
    async fn org_project_role(&self, project_id: u64, member_id: u64) -> Result<Option<u8>, DbErr> {
      dispatch_any!(self, r => r.org_project_role(project_id, member_id))
    }
    async fn org_project_roster(&self, actor: u64, org_id: u64, after: Option<OrgProjectRosterCursor>, limit: u32) -> Result<Page<OrgProjectRosterRow, OrgProjectRosterCursor>, DbErr> {
      dispatch_any!(self, r => r.org_project_roster(actor, org_id, after, limit))
    }
    async fn org_project_set_cap(&self, actor: u64, project_id: u64, cap_minor: u64) -> Result<bool, DbErr> {
      dispatch_any!(self, r => r.org_project_set_cap(actor, project_id, cap_minor))
    }
    async fn org_project_set_role(&self, actor: u64, uid: u64, org_id: u64, project_id: u64, member_id: u64, role: u8) -> Result<bool, DbErr> {
      dispatch_any!(self, r => r.org_project_set_role(actor, uid, org_id, project_id, member_id, role))
    }
    async fn org_project_ticket(&self, actor: u64, org_id: u64, project_id: u64, member_id: u64, request_id: u64) -> Result<Option<OrgProjectTicketRow>, DbErr> {
      dispatch_any!(self, r => r.org_project_ticket(actor, org_id, project_id, member_id, request_id))
    }
  }

  impl ReportRaw for AnyRaw {
    async fn report_bind(&self, site_id: u64, org_id: u64) -> Result<Option<u64>, DbErr> {
      dispatch_any!(self, r => r.report_bind(site_id, org_id))
    }
    async fn report_get(&self, period: u32) -> Result<Option<ReportGetRow>, DbErr> {
      dispatch_any!(self, r => r.report_get(period))
    }
    async fn report_owner(&self) -> Result<Option<(u64, u64)>, DbErr> {
      dispatch_any!(self, r => r.report_owner())
    }
    async fn report_publish(&self, arg: ReportPublishArg<'_>) -> Result<Option<u64>, DbErr> {
      dispatch_any!(self, r => r.report_publish(arg))
    }
  }

  impl SiteRaw for AnyRaw {
    async fn close(self) -> Result<(), DbErr> {
      dispatch_any!(self, r => r.close())
    }
  }
}
