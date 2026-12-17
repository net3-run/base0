// DON'T EDIT , GEN BY base0_gen

use core::future::Future;

use base0_trait::{RawErr, stream::Page};

pub type OrgJoinedCursor = u64;
pub type OrgOwnedCursor = u64;

/// Generated raw `org` contract for module `org`.
pub trait OrgRaw: RawErr {
  fn org_joined(&self, uid: u64, after: Option<OrgJoinedCursor>, limit: u32) -> impl Future<Output = Result<Page<(u64,), OrgJoinedCursor>, Self::Err>>;
  fn org_owned(&self, uid: u64, after: Option<OrgOwnedCursor>, limit: u32) -> impl Future<Output = Result<Page<(u64, String), OrgOwnedCursor>, Self::Err>>;
}

pub struct OrgProjectBindArg<'a> {
  pub actor: u64,
  pub org_id: u64,
  pub project_id: u64,
  pub origin: u64,
  pub engine: &'a str,
  pub db_id: u64,
  pub ref_set: u8,
  pub ref_id: u64,
}
pub type OrgProjectDbLiRow = (u64, u64, String, u64);
pub type OrgProjectDbLiCursor = u64;
pub struct OrgProjectFinishArg<'a> {
  pub actor: u64,
  pub org_id: u64,
  pub project_id: u64,
  pub member_id: u64,
  pub ticket_id: u64,
  pub origin: u64,
  pub engine: &'a str,
  pub db_id: u64,
  pub ref_set: u8,
  pub ref_id: u64,
  pub first_period: u32,
  pub from_s: u64,
  pub until_s: u64,
}
pub type OrgProjectGetRow = (u64, u64, String);
pub type OrgProjectGrantedCursor = u64;
pub type OrgProjectLiCursor = u64;
pub type OrgProjectPendingRow = (u64, u64, u64, u64, String, String, u8, u64);
pub type OrgProjectPendingCursor = u64;
pub struct OrgProjectRequestArg<'a> {
  pub actor: u64,
  pub org_id: u64,
  pub project_id: u64,
  pub member_id: u64,
  pub request_id: u64,
  pub origin: u64,
  pub engine: &'a str,
  pub name: &'a str,
  pub ref_set: u8,
  pub ref_id: u64,
}
pub type OrgProjectRosterRow = (u64, u64, u8, String, u64);
pub type OrgProjectRosterCursor = u64;
pub type OrgProjectTicketRow = (u64, u64, String, String, u8, u64, u64, u32);

/// Generated raw `org_project` contract for module `org`.
pub trait OrgProjectRaw: RawErr {
  fn org_project_bind(&self, arg: OrgProjectBindArg<'_>) -> impl Future<Output = Result<Option<u64>, Self::Err>>;
  fn org_project_cap(&self, project_id: u64) -> impl Future<Output = Result<Option<u64>, Self::Err>>;
  fn org_project_claim(&self, actor: u64, org_id: u64, project_id: u64, ticket_id: u64, previous: u64, member_id: u64) -> impl Future<Output = Result<bool, Self::Err>>;
  fn org_project_clear_cap(&self, actor: u64, project_id: u64) -> impl Future<Output = Result<bool, Self::Err>>;
  fn org_project_db_li(&self, project_id: u64, after: Option<OrgProjectDbLiCursor>, limit: u32) -> impl Future<Output = Result<Page<OrgProjectDbLiRow, OrgProjectDbLiCursor>, Self::Err>>;
  fn org_project_ensure(&self, org_id: u64, uid: u64, name: &str) -> impl Future<Output = Result<Option<u64>, Self::Err>>;
  fn org_project_finish(&self, arg: OrgProjectFinishArg<'_>) -> impl Future<Output = Result<Option<u64>, Self::Err>>;
  fn org_project_get(&self, project_id: u64) -> impl Future<Output = Result<Option<OrgProjectGetRow>, Self::Err>>;
  fn org_project_granted(&self, member_id: u64, after: Option<OrgProjectGrantedCursor>, limit: u32) -> impl Future<Output = Result<Page<(u64, u8), OrgProjectGrantedCursor>, Self::Err>>;
  fn org_project_join_org(&self, actor: u64, org_id: u64, uid: u64, role: u8) -> impl Future<Output = Result<Option<u64>, Self::Err>>;
  fn org_project_leave_org(&self, actor: u64, org_id: u64, uid: u64) -> impl Future<Output = Result<bool, Self::Err>>;
  fn org_project_li(&self, org_id: u64, after: Option<OrgProjectLiCursor>, limit: u32) -> impl Future<Output = Result<Page<(u64, String), OrgProjectLiCursor>, Self::Err>>;
  fn org_project_member(&self, org_id: u64, uid: u64) -> impl Future<Output = Result<Option<(u64, u8)>, Self::Err>>;
  fn org_project_open(&self, app: &str, customer: &str, uid: u64, name: &str) -> impl Future<Output = Result<Option<(u64, u64)>, Self::Err>>;
  fn org_project_org(&self, org_id: u64) -> impl Future<Output = Result<Option<(u64, String)>, Self::Err>>;
  fn org_project_pending(&self, actor: u64, org_id: u64, project_id: u64, after: Option<OrgProjectPendingCursor>, limit: u32) -> impl Future<Output = Result<Page<OrgProjectPendingRow, OrgProjectPendingCursor>, Self::Err>>;
  fn org_project_request(&self, arg: OrgProjectRequestArg<'_>) -> impl Future<Output = Result<Option<u64>, Self::Err>>;
  fn org_project_resolve(&self, origin: u64, engine: &str, db_id: u64) -> impl Future<Output = Result<Option<(u64, u64)>, Self::Err>>;
  fn org_project_revoke(&self, actor: u64, uid: u64, org_id: u64, project_id: u64, member_id: u64) -> impl Future<Output = Result<bool, Self::Err>>;
  fn org_project_role(&self, project_id: u64, member_id: u64) -> impl Future<Output = Result<Option<u8>, Self::Err>>;
  fn org_project_roster(&self, actor: u64, org_id: u64, after: Option<OrgProjectRosterCursor>, limit: u32) -> impl Future<Output = Result<Page<OrgProjectRosterRow, OrgProjectRosterCursor>, Self::Err>>;
  fn org_project_set_cap(&self, actor: u64, project_id: u64, cap_minor: u64) -> impl Future<Output = Result<bool, Self::Err>>;
  fn org_project_set_role(&self, actor: u64, uid: u64, org_id: u64, project_id: u64, member_id: u64, role: u8) -> impl Future<Output = Result<bool, Self::Err>>;
  fn org_project_ticket(&self, actor: u64, org_id: u64, project_id: u64, member_id: u64, request_id: u64) -> impl Future<Output = Result<Option<OrgProjectTicketRow>, Self::Err>>;
}
