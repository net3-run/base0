// DON'T EDIT , GEN BY base0_gen

use core::future::Future;
use std::net::IpAddr;

use base0_trait::{RawErr, stream::Page};

pub type AuditLogByActionRow = (u64, u64, u64, u64, String, u64, u64, Option<IpAddr>, Vec<u8>, u8, u64, u64, u64);
pub type AuditLogByActionCursor = (u64, u64);
pub type AuditLogByDeviceRow = (u64, u64, u64, u64, String, u64, u64, Option<IpAddr>, Vec<u8>, u8, u64, u64, u64);
pub type AuditLogByDeviceCursor = (u64, u64);
pub type AuditLogByIpRow = (u64, u64, u64, u64, String, u64, u64, Option<IpAddr>, Vec<u8>, u8, u64, u64, u64);
pub type AuditLogByIpCursor = (u64, u64);
pub type AuditLogByOpRow = (u64, u64, u64, u64, String, u64, u64, Option<IpAddr>, Vec<u8>, u8, u64, u64, u64);
pub type AuditLogByOpCursor = (u64, u64);
pub type AuditLogByUidRow = (u64, u64, u64, u64, String, u64, u64, Option<IpAddr>, Vec<u8>, u8, u64, u64, u64);
pub type AuditLogByUidCursor = (u64, u64);

/// Generated raw `audit_log` contract for module `audit`.
pub trait AuditLogRaw: RawErr {
  fn audit_log_action_id(&self, name: &str) -> impl Future<Output = Result<u64, Self::Err>>;
  fn audit_log_add(&self, uid: u64, device_id: u64, action: &str, op_id: u64, ip: Option<IpAddr>, val: &[u8]) -> impl Future<Output = Result<u64, Self::Err>>;
  fn audit_log_by_action(&self, action: &str, after: Option<AuditLogByActionCursor>, limit: u32) -> impl Future<Output = Result<Page<AuditLogByActionRow, AuditLogByActionCursor>, Self::Err>>;
  fn audit_log_by_device(&self, device_id: u64, after: Option<AuditLogByDeviceCursor>, limit: u32) -> impl Future<Output = Result<Page<AuditLogByDeviceRow, AuditLogByDeviceCursor>, Self::Err>>;
  fn audit_log_by_ip(&self, ip: Option<IpAddr>, after: Option<AuditLogByIpCursor>, limit: u32) -> impl Future<Output = Result<Page<AuditLogByIpRow, AuditLogByIpCursor>, Self::Err>>;
  fn audit_log_by_op(&self, op_id: u64, after: Option<AuditLogByOpCursor>, limit: u32) -> impl Future<Output = Result<Page<AuditLogByOpRow, AuditLogByOpCursor>, Self::Err>>;
  fn audit_log_by_uid(&self, uid: u64, after: Option<AuditLogByUidCursor>, limit: u32) -> impl Future<Output = Result<Page<AuditLogByUidRow, AuditLogByUidCursor>, Self::Err>>;
  fn audit_log_purge_before(&self, before_ts: u64, limit: i64) -> impl Future<Output = Result<u64, Self::Err>>;
}
