// DON'T EDIT , GEN BY base0_gen

use core::future::Future;

use base0_trait::RawErr;

pub type IamAdminLiRow = (u64, u64, u64, u8);

/// Generated raw `iam_admin` contract for module `iam`.
pub trait IamAdminRaw: RawErr {
  fn iam_admin_li(&self) -> impl Future<Output = Result<Vec<IamAdminLiRow>, Self::Err>>;
  fn iam_admin_rm(&self, uid: u64) -> impl Future<Output = Result<bool, Self::Err>>;
  fn iam_admin_role(&self, uid: u64) -> impl Future<Output = Result<Option<u8>, Self::Err>>;
  fn iam_admin_set(&self, uid: u64, op_id: u64, role: u8) -> impl Future<Output = Result<(), Self::Err>>;
}

/// Generated raw `iam_agent` contract for module `iam`.
pub trait IamAgentRaw: RawErr {
  fn iam_agent_get(&self, id: u64) -> impl Future<Output = Result<Option<String>, Self::Err>>;
  fn iam_agent_id_by_hash(&self, hash: u128) -> impl Future<Output = Result<Option<u64>, Self::Err>>;
  fn iam_agent_intern(&self, hash: u128, val: &str) -> impl Future<Output = Result<u64, Self::Err>>;
}

/// Generated raw `iam_device` contract for module `iam`.
pub trait IamDeviceRaw: RawErr {
  fn iam_device_add(&self, agent_id: u64, token: &[u8]) -> impl Future<Output = Result<u64, Self::Err>>;
  fn iam_device_by_token(&self, token: &[u8]) -> impl Future<Output = Result<Option<(u64, u64)>, Self::Err>>;
  fn iam_device_rm(&self, device_id: u64) -> impl Future<Output = Result<bool, Self::Err>>;
  fn iam_device_set_agent(&self, device_id: u64, agent_id: u64) -> impl Future<Output = Result<bool, Self::Err>>;
}

pub type IamMailLiRow = (u64, String, u64);
pub type IamMailPrimaryRow = (u64, String, u64);

/// Generated raw `iam_mail` contract for module `iam`.
pub trait IamMailRaw: RawErr {
  fn iam_mail_bind(&self, uid: u64, host: &str, prefix: &str) -> impl Future<Output = Result<Option<u64>, Self::Err>>;
  fn iam_mail_intern(&self, host: &str, prefix: &str) -> impl Future<Output = Result<u64, Self::Err>>;
  fn iam_mail_li(&self, uid: u64) -> impl Future<Output = Result<Vec<IamMailLiRow>, Self::Err>>;
  fn iam_mail_primary(&self, uid: u64) -> impl Future<Output = Result<Option<IamMailPrimaryRow>, Self::Err>>;
  fn iam_mail_set_primary(&self, uid: u64, mail_id: u64) -> impl Future<Output = Result<bool, Self::Err>>;
  fn iam_mail_uid_by_addr(&self, host: &str, prefix: &str) -> impl Future<Output = Result<Option<u64>, Self::Err>>;
  fn iam_mail_unbind(&self, uid: u64, host: &str, prefix: &str) -> impl Future<Output = Result<bool, Self::Err>>;
}

/// Generated raw `iam_signed` contract for module `iam`.
pub trait IamSignedRaw: RawErr {
  fn iam_signed_cur_uid(&self, device_id: u64) -> impl Future<Output = Result<Option<u64>, Self::Err>>;
  fn iam_signed_device_li(&self, uid: u64) -> impl Future<Output = Result<Vec<(u64, u64)>, Self::Err>>;
  fn iam_signed_history_uid_li(&self, device_id: u64) -> impl Future<Output = Result<Vec<u64>, Self::Err>>;
  fn iam_signed_sign_in(&self, device_id: u64, uid: u64) -> impl Future<Output = Result<u64, Self::Err>>;
  fn iam_signed_sign_out(&self, device_id: u64, uid: u64) -> impl Future<Output = Result<bool, Self::Err>>;
  fn iam_signed_sign_out_device(&self, device_id: u64) -> impl Future<Output = Result<u64, Self::Err>>;
  fn iam_signed_sign_out_uid(&self, uid: u64) -> impl Future<Output = Result<u64, Self::Err>>;
  fn iam_signed_uid_li(&self, device_id: u64) -> impl Future<Output = Result<Vec<(u64, u64)>, Self::Err>>;
}

/// Generated raw `iam_uid` contract for module `iam`.
pub trait IamUidRaw: RawErr {
  fn iam_uid_add(&self, name: &str) -> impl Future<Output = Result<u64, Self::Err>>;
  fn iam_uid_get(&self, uid: u64) -> impl Future<Output = Result<Option<(u64, String)>, Self::Err>>;
  fn iam_uid_rename(&self, uid: u64, name: &str) -> impl Future<Output = Result<bool, Self::Err>>;
}
