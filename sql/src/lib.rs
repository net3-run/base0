// DON'T EDIT , GEN BY base0_gen

//! Unified PostgreSQL 19 DDL, functions, migrations, and call SQL constants.

use base0_trait::base::Mig;

const fn latest_ver(up_li: &[Mig]) -> u32 {
  if up_li.is_empty() {
    1
  } else {
    up_li[up_li.len() - 1].ver
  }
}

pub const SITE_UP_LI: &[Mig] = &[];
pub const SITE0_UP_LI: &[Mig] = &[];

/// Current baseline schema version for every site database (`scope = 0`).
pub const SITE_VER: u32 = latest_ver(SITE_UP_LI);
/// Current baseline schema version for root site control-plane tables (`scope = 1`).
pub const SITE0_VER: u32 = latest_ver(SITE0_UP_LI);

pub const SITE_DDL_ALL: &str = concat!(
  include_str!("../ddl/ext.sql"),
  "\n",
  include_str!("../gen/site_ddl.sql"),
  "\n",
  include_str!("../gen/site_cnt.sql"),
  "\n",
);

pub const SITE_FN_ALL: &str = concat!(
  include_str!("../gen/site_fn.sql"),
  "\n",
  include_str!("../gen/site_stream.sql"),
  "\n",
  include_str!("../gen/site_cnt_fn.sql"),
  "\n",
);

pub const SITE0_DDL_ALL: &str = concat!(
  include_str!("../gen/site0_ddl.sql"),
  "\n",
  include_str!("../gen/site0_cnt.sql"),
  "\n",
);

pub const SITE0_FN_ALL: &str = concat!(
  include_str!("../gen/site0_fn.sql"),
  "\n",
  include_str!("../gen/site0_stream.sql"),
  "\n",
  include_str!("../gen/site0_cnt_fn.sql"),
  "\n",
);

pub mod pg {
  pub const DB_EXISTS: &str = include_str!("../pg/db/exists.sql");
  pub const DB_LOCK: &str = include_str!("../pg/db/lock.sql");
  pub const DB_NEW: &str = include_str!("../pg/db/new.sql");
  pub const DB_OWNER: &str = include_str!("../pg/db/owner.sql");
  pub const DB_REVOKE_PUBLIC: &str = include_str!("../pg/db/revoke_public.sql");
  pub const DB_TPL_LOCK: &str = include_str!("../pg/db/tpl_lock.sql");
  pub const DB_TPL_UNLOCK: &str = include_str!("../pg/db/tpl_unlock.sql");
  pub const DB_UNLOCK: &str = include_str!("../pg/db/unlock.sql");

  pub const ROLE_ADD_PROBE: &str = include_str!("../pg/role/add_probe.sql");
  pub const ROLE_EXISTS: &str = include_str!("../pg/role/exists.sql");
  pub const ROLE_GRANT_RO: &str = include_str!("../pg/role/grant_ro.sql");
  pub const ROLE_LI: &str = include_str!("../pg/role/li.sql");
  pub const ROLE_NEW_RO: &str = include_str!("../pg/role/new_ro.sql");
  pub const ROLE_NEW_RW: &str = include_str!("../pg/role/new_rw.sql");
  pub const ROLE_PASSWD: &str = include_str!("../pg/role/passwd.sql");
  pub const ROLE_REASSIGN: &str = include_str!("../pg/role/reassign.sql");
  pub const ROLE_RM: &str = include_str!("../pg/role/rm.sql");
  pub const ROLE_RM_PROBE: &str = include_str!("../pg/role/rm_probe.sql");
  pub const ROLE_TERM: &str = include_str!("../pg/role/term.sql");

  pub const SITE_DB_ACL: &str = include_str!("../pg/site/db_acl.sql");
  pub const SITE_DB_INIT: &str = include_str!("../pg/site/db_init.sql");
  pub const SITE_DB_NEW: &str = include_str!("../pg/site/db_new.sql");
  pub const SITE_DB_RM: &str = include_str!("../pg/site/db_rm.sql");
  pub const SITE_RO_NEW: &str = include_str!("../pg/site/ro_new.sql");
  pub const SITE_ROLE_NEW: &str = include_str!("../pg/site/role_new.sql");
  pub const SITE_SUB_LI: &str = include_str!("../pg/site/sub_li.sql");
  pub const SITE_TERM: &str = include_str!("../pg/site/term.sql");
}

pub mod site {
  pub const AUDIT_LOG_ACTION_ID: &str = "SELECT audit_log_action_id($1);";
  pub const AUDIT_LOG_ADD: &str = "SELECT audit_log_add($1, $2, $3, $4, $5, $6);";
  pub const AUDIT_LOG_BY_ACTION_FIRST: &str = "SELECT * FROM public.audit_log_by_action_first($1, $2);";
  pub const AUDIT_LOG_BY_ACTION_NEXT: &str = "SELECT * FROM public.audit_log_by_action_next($1, $2, $3, $4);";
  pub const AUDIT_LOG_BY_DEVICE_FIRST: &str = "SELECT * FROM public.audit_log_by_device_first($1, $2);";
  pub const AUDIT_LOG_BY_DEVICE_NEXT: &str = "SELECT * FROM public.audit_log_by_device_next($1, $2, $3, $4);";
  pub const AUDIT_LOG_BY_IP_FIRST: &str = "SELECT * FROM public.audit_log_by_ip_first($1, $2);";
  pub const AUDIT_LOG_BY_IP_NEXT: &str = "SELECT * FROM public.audit_log_by_ip_next($1, $2, $3, $4);";
  pub const AUDIT_LOG_BY_OP_FIRST: &str = "SELECT * FROM public.audit_log_by_op_first($1, $2);";
  pub const AUDIT_LOG_BY_OP_NEXT: &str = "SELECT * FROM public.audit_log_by_op_next($1, $2, $3, $4);";
  pub const AUDIT_LOG_BY_UID_FIRST: &str = "SELECT * FROM public.audit_log_by_uid_first($1, $2);";
  pub const AUDIT_LOG_BY_UID_NEXT: &str = "SELECT * FROM public.audit_log_by_uid_next($1, $2, $3, $4);";
  pub const AUDIT_LOG_PURGE_BEFORE: &str = "SELECT audit_log_purge_before($1, $2);";

  pub const FX_ADD: &str = "SELECT fx_add($1, $2, $3, $4, $5, $6, $7);";
  pub const FX_AT: &str = "SELECT * FROM fx_at($1, $2, $3);";
  pub const FX_CURRENCY_DISABLE: &str = "SELECT fx_currency_disable($1);";
  pub const FX_CURRENCY_ENABLE: &str = "SELECT fx_currency_enable($1);";
  pub const FX_CURRENCY_GET: &str = "SELECT * FROM fx_currency_get($1);";
  pub const FX_CURRENCY_LI: &str = "SELECT * FROM fx_currency_li();";
  pub const FX_CURRENCY_SEED: &str = "SELECT fx_currency_seed();";
  pub const FX_GET: &str = "SELECT * FROM fx_get($1);";
  pub const FX_HISTORY: &str = "SELECT * FROM fx_history($1, $2, $3);";

  pub const IAM_ADMIN_LI: &str = "SELECT * FROM iam_admin_li();";
  pub const IAM_ADMIN_RM: &str = "SELECT iam_admin_rm($1);";
  pub const IAM_ADMIN_ROLE: &str = "SELECT iam_admin_role($1);";
  pub const IAM_ADMIN_SET: &str = "SELECT iam_admin_set($1, $2, $3);";

  pub const IAM_AGENT_GET: &str = "SELECT iam_agent_get($1);";
  pub const IAM_AGENT_ID_BY_HASH: &str = "SELECT iam_agent_id_by_hash($1);";
  pub const IAM_AGENT_INTERN: &str = "SELECT iam_agent_intern($1, $2);";

  pub const IAM_DEVICE_ADD: &str = "SELECT iam_device_add($1, $2);";
  pub const IAM_DEVICE_BY_TOKEN: &str = "SELECT * FROM iam_device_by_token($1);";
  pub const IAM_DEVICE_RM: &str = "SELECT iam_device_rm($1);";
  pub const IAM_DEVICE_SET_AGENT: &str = "SELECT iam_device_set_agent($1, $2);";

  pub const IAM_MAIL_BIND: &str = "SELECT iam_mail_bind($1, $2, $3);";
  pub const IAM_MAIL_INTERN: &str = "SELECT iam_mail_intern($1, $2);";
  pub const IAM_MAIL_LI: &str = "SELECT * FROM iam_mail_li($1);";
  pub const IAM_MAIL_PRIMARY: &str = "SELECT * FROM iam_mail_primary($1);";
  pub const IAM_MAIL_SET_PRIMARY: &str = "SELECT iam_mail_set_primary($1, $2);";
  pub const IAM_MAIL_UID_BY_ADDR: &str = "SELECT iam_mail_uid_by_addr($1, $2);";
  pub const IAM_MAIL_UNBIND: &str = "SELECT iam_mail_unbind($1, $2, $3);";

  pub const IAM_SIGNED_CUR_UID: &str = "SELECT iam_signed_cur_uid($1);";
  pub const IAM_SIGNED_DEVICE_LI: &str = "SELECT * FROM iam_signed_device_li($1);";
  pub const IAM_SIGNED_HISTORY_UID_LI: &str = "SELECT * FROM iam_signed_history_uid_li($1);";
  pub const IAM_SIGNED_SIGN_IN: &str = "SELECT iam_signed_sign_in($1, $2);";
  pub const IAM_SIGNED_SIGN_OUT: &str = "SELECT iam_signed_sign_out($1, $2);";
  pub const IAM_SIGNED_SIGN_OUT_DEVICE: &str = "SELECT iam_signed_sign_out_device($1);";
  pub const IAM_SIGNED_SIGN_OUT_UID: &str = "SELECT iam_signed_sign_out_uid($1);";
  pub const IAM_SIGNED_UID_LI: &str = "SELECT * FROM iam_signed_uid_li($1);";

  pub const IAM_UID_ADD: &str = "SELECT iam_uid_add($1);";
  pub const IAM_UID_GET: &str = "SELECT * FROM iam_uid_get($1);";
  pub const IAM_UID_RENAME: &str = "SELECT iam_uid_rename($1, $2);";

  pub const MIG_LATEST: &str = "SELECT mig_latest($1);";
  pub const MIG_RECORD: &str = "SELECT mig_record($1, $2);";

  pub const ORG_JOINED_FIRST: &str = "SELECT * FROM public.org_joined_first($1, $2);";
  pub const ORG_JOINED_NEXT: &str = "SELECT * FROM public.org_joined_next($1, $2, $3);";
  pub const ORG_OWNED_FIRST: &str = "SELECT * FROM public.org_owned_first($1, $2);";
  pub const ORG_OWNED_NEXT: &str = "SELECT * FROM public.org_owned_next($1, $2, $3);";

  pub const ORG_PROJECT_BIND: &str = "SELECT org_project_bind($1, $2, $3, $4, $5, $6, $7, $8);";
  pub const ORG_PROJECT_CAP: &str = "SELECT org_project_cap($1);";
  pub const ORG_PROJECT_CLAIM: &str = "SELECT org_project_claim($1, $2, $3, $4, $5, $6);";
  pub const ORG_PROJECT_CLEAR_CAP: &str = "SELECT org_project_clear_cap($1, $2);";
  pub const ORG_PROJECT_DB_LI_FIRST: &str = "SELECT * FROM public.org_project_db_li_first($1, $2);";
  pub const ORG_PROJECT_DB_LI_NEXT: &str = "SELECT * FROM public.org_project_db_li_next($1, $2, $3);";
  pub const ORG_PROJECT_ENSURE: &str = "SELECT org_project_ensure($1, $2, $3);";
  pub const ORG_PROJECT_FINISH: &str = "SELECT org_project_finish($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13);";
  pub const ORG_PROJECT_GET: &str = "SELECT * FROM org_project_get($1);";
  pub const ORG_PROJECT_GRANTED_FIRST: &str = "SELECT * FROM public.org_project_granted_first($1, $2);";
  pub const ORG_PROJECT_GRANTED_NEXT: &str = "SELECT * FROM public.org_project_granted_next($1, $2, $3);";
  pub const ORG_PROJECT_JOIN_ORG: &str = "SELECT org_project_join_org($1, $2, $3, $4);";
  pub const ORG_PROJECT_LEAVE_ORG: &str = "SELECT org_project_leave_org($1, $2, $3);";
  pub const ORG_PROJECT_LI_FIRST: &str = "SELECT * FROM public.org_project_li_first($1, $2);";
  pub const ORG_PROJECT_LI_NEXT: &str = "SELECT * FROM public.org_project_li_next($1, $2, $3);";
  pub const ORG_PROJECT_MEMBER: &str = "SELECT * FROM org_project_member($1, $2);";
  pub const ORG_PROJECT_OPEN: &str = "SELECT * FROM org_project_open($1, $2, $3, $4);";
  pub const ORG_PROJECT_ORG: &str = "SELECT * FROM org_project_org($1);";
  pub const ORG_PROJECT_PENDING_FIRST: &str = "SELECT * FROM public.org_project_pending_first($1, $2, $3, $4);";
  pub const ORG_PROJECT_PENDING_NEXT: &str = "SELECT * FROM public.org_project_pending_next($1, $2, $3, $4, $5);";
  pub const ORG_PROJECT_REQUEST: &str = "SELECT org_project_request($1, $2, $3, $4, $5, $6, $7, $8, $9, $10);";
  pub const ORG_PROJECT_RESOLVE: &str = "SELECT * FROM org_project_resolve($1, $2, $3);";
  pub const ORG_PROJECT_REVOKE: &str = "SELECT org_project_revoke($1, $2, $3, $4, $5);";
  pub const ORG_PROJECT_ROLE: &str = "SELECT org_project_role($1, $2);";
  pub const ORG_PROJECT_ROSTER_FIRST: &str = "SELECT * FROM public.org_project_roster_first($1, $2, $3);";
  pub const ORG_PROJECT_ROSTER_NEXT: &str = "SELECT * FROM public.org_project_roster_next($1, $2, $3, $4);";
  pub const ORG_PROJECT_SET_CAP: &str = "SELECT org_project_set_cap($1, $2, $3);";
  pub const ORG_PROJECT_SET_ROLE: &str = "SELECT org_project_set_role($1, $2, $3, $4, $5, $6);";
  pub const ORG_PROJECT_TICKET: &str = "SELECT * FROM org_project_ticket($1, $2, $3, $4, $5);";

  pub const BILL_ACCESS: &str = "SELECT bill_access($1, $2, $3);";
  pub const BILL_BY_ORG_FIRST: &str = "SELECT * FROM public.bill_by_org_first($1, $2, $3, $4);";
  pub const BILL_BY_ORG_NEXT: &str = "SELECT * FROM public.bill_by_org_next($1, $2, $3, $4, $5);";
  pub const BILL_BY_PROJECT_FIRST: &str = "SELECT * FROM public.bill_by_project_first($1, $2, $3, $4, $5);";
  pub const BILL_BY_PROJECT_NEXT: &str = "SELECT * FROM public.bill_by_project_next($1, $2, $3, $4, $5, $6);";
  pub const BILL_CLOSE: &str = "SELECT bill_close($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11);";
  pub const BILL_CURRENT: &str = "SELECT * FROM bill_current($1, $2);";
  pub const BILL_ESTIMATE: &str = "SELECT bill_estimate($1, $2, $3, $4, $5, $6);";
  pub const BILL_EXPORT: &str = "SELECT * FROM bill_export($1, $2, $3, $4, $5, $6, $7, $8);";
  pub const BILL_GET: &str = "SELECT * FROM bill_get($1, $2, $3, $4);";
  pub const BILL_HISTORY_FIRST: &str = "SELECT * FROM public.bill_history_first($1, $2, $3);";
  pub const BILL_HISTORY_NEXT: &str = "SELECT * FROM public.bill_history_next($1, $2, $3, $4);";
  pub const BILL_INVENTORY_FIRST: &str = "SELECT * FROM public.bill_inventory_first($1, $2, $3);";
  pub const BILL_INVENTORY_NEXT: &str = "SELECT * FROM public.bill_inventory_next($1, $2, $3, $4);";
  pub const BILL_LOSS_GET: &str = "SELECT * FROM bill_loss_get($1, $2, $3, $4);";
  pub const BILL_LOSS_LI: &str = "SELECT * FROM bill_loss_li($1, $2, $3);";
  pub const BILL_LOSS_SET: &str = "SELECT bill_loss_set($1, $2, $3, $4, $5);";
  pub const BILL_METER_PAGE_FIRST: &str = "SELECT * FROM public.bill_meter_page_first($1, $2, $3);";
  pub const BILL_METER_PAGE_NEXT: &str = "SELECT * FROM public.bill_meter_page_next($1, $2, $3, $4);";
  pub const BILL_POLICY_GET: &str = "SELECT * FROM bill_policy_get($1, $2);";
  pub const BILL_POLICY_LIMIT: &str = "SELECT bill_policy_limit($1, $2, $3, $4, $5);";
  pub const BILL_POLICY_OPEN: &str = "SELECT bill_policy_open($1, $2, $3, $4, $5, $6, $7, $8);";
  pub const BILL_PRICE_ADD: &str = "SELECT bill_price_add($1, $2, $3, $4, $5, $6);";
  pub const BILL_PRICE_GET: &str = "SELECT * FROM bill_price_get($1, $2, $3);";
  pub const BILL_RECEIPT_ADD: &str = "SELECT bill_receipt_add($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13);";
  pub const BILL_RECEIPT_LI: &str = "SELECT * FROM bill_receipt_li($1, $2, $3);";
  pub const BILL_RECORD: &str = "SELECT bill_record($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13);";
  pub const BILL_SCHEDULE: &str = "SELECT bill_schedule($1, $2, $3, $4, $5, $6, $7, $8, $9, $10);";
  pub const BILL_SHARE_ADD: &str = "SELECT bill_share_add($1, $2, $3, $4, $5, $6, $7, $8, $9);";
  pub const BILL_SHARE_PAGE_FIRST: &str = "SELECT * FROM public.bill_share_page_first($1, $2, $3);";
  pub const BILL_SHARE_PAGE_NEXT: &str = "SELECT * FROM public.bill_share_page_next($1, $2, $3, $4);";
  pub const BILL_SPEND_FIRST: &str = "SELECT * FROM public.bill_spend_first($1, $2, $3);";
  pub const BILL_SPEND_NEXT: &str = "SELECT * FROM public.bill_spend_next($1, $2, $3, $4);";
  pub const BILL_STATEMENT: &str = "SELECT * FROM bill_statement($1, $2, $3);";
  pub const BILL_TAIL: &str = "SELECT bill_tail($1, $2);";

  pub const BILL_CHANNEL_ADD: &str = "SELECT bill_channel_add($1, $2);";
  pub const BILL_CHANNEL_CURRENCY_SET: &str = "SELECT bill_channel_currency_set($1, $2, $3);";
  pub const BILL_CHANNEL_GET: &str = "SELECT * FROM bill_channel_get($1);";
  pub const BILL_CHANNEL_LI_FIRST: &str = "SELECT * FROM public.bill_channel_li_first($1);";
  pub const BILL_CHANNEL_LI_NEXT: &str = "SELECT * FROM public.bill_channel_li_next($1, $2);";
  pub const BILL_CHANNEL_SET: &str = "SELECT bill_channel_set($1, $2, $3);";

  pub const BILL_METHOD_ADD: &str = "SELECT bill_method_add($1, $2, $3, $4);";
  pub const BILL_METHOD_APPROVE: &str = "SELECT bill_method_approve($1, $2, $3, $4);";
  pub const BILL_METHOD_CHECK: &str = "SELECT * FROM bill_method_check($1, $2, $3, $4);";
  pub const BILL_METHOD_DETACH: &str = "SELECT bill_method_detach($1, $2);";
  pub const BILL_METHOD_LI_FIRST: &str = "SELECT * FROM public.bill_method_li_first($1, $2);";
  pub const BILL_METHOD_LI_NEXT: &str = "SELECT * FROM public.bill_method_li_next($1, $2, $3);";
  pub const BILL_METHOD_LINKED_FIRST: &str = "SELECT * FROM public.bill_method_linked_first($1, $2, $3);";
  pub const BILL_METHOD_LINKED_NEXT: &str = "SELECT * FROM public.bill_method_linked_next($1, $2, $3, $4);";
  pub const BILL_METHOD_OFFER: &str = "SELECT bill_method_offer($1, $2, $3, $4, $5, $6);";
  pub const BILL_METHOD_QUEUE_FIRST: &str = "SELECT * FROM public.bill_method_queue_first($1, $2, $3);";
  pub const BILL_METHOD_QUEUE_NEXT: &str = "SELECT * FROM public.bill_method_queue_next($1, $2, $3, $4, $5);";
  pub const BILL_METHOD_REVOKE: &str = "SELECT bill_method_revoke($1, $2, $3);";

  pub const REPORT_BIND: &str = "SELECT report_bind($1, $2);";
  pub const REPORT_GET: &str = "SELECT * FROM report_get($1);";
  pub const REPORT_OWNER: &str = "SELECT * FROM report_owner();";
  pub const REPORT_PUBLISH: &str = "SELECT report_publish($1, $2, $3, $4, $5, $6, $7, $8, $9, $10);";
}

pub mod site0 {}
