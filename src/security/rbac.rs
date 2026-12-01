use crate::api_types::ApiError;
use crate::db::{ThermoStore, UserRole};
use axum::http::StatusCode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
  OperateFloor, // Create/edit jobs, run tables, log incidents, chat, adjust stock
  DeleteRecords, // Delete jobs or inventory SKUs
  ExportFullCsv, // Export full CSV reports
  ManageUsers,  // Change operator roles & view full audit trail
}

pub fn role_has_permission(role: UserRole, perm: Permission) -> bool {
  match role {
    UserRole::Admin => true,
    UserRole::Lead => matches!(
      perm,
      Permission::OperateFloor
        | Permission::DeleteRecords
        | Permission::ExportFullCsv
    ),
    UserRole::Operator => {
      matches!(perm, Permission::OperateFloor | Permission::ExportFullCsv)
    }
  }
}

pub fn lookup_user_role(store: &ThermoStore, username: &str) -> UserRole {
  store
    .users
    .iter()
    .find(|u| u.username.eq_ignore_ascii_case(username))
    .map(|u| u.role)
    .unwrap_or(UserRole::Operator)
}

pub fn require_permission(
  store: &ThermoStore,
  username: &str,
  perm: Permission,
) -> Result<UserRole, ApiError> {
  let role = lookup_user_role(store, username);
  if role_has_permission(role, perm) {
    Ok(role)
  } else {
    Err(ApiError {
            status: StatusCode::FORBIDDEN,
            code: "INSUFFICIENT_ROLE",
            message: format!(
                "Role '{:?}' does not have permission for this action (Lead or Admin required).",
                role
            ),
        })
  }
}
