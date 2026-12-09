use crate::api_types::ApiError;
use crate::db::{ThermoStore, UserRole};
use axum::http::StatusCode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
  OperateFloor,
  DeleteRecords,
  ExportFullCsv,
  ManageUsers,
}

impl Permission {
  pub fn required_role_hint(self) -> &'static str {
    match self {
      Permission::OperateFloor | Permission::ExportFullCsv => {
        "Operator, Lead, or Admin"
      }
      Permission::DeleteRecords => "Lead or Admin",
      Permission::ManageUsers => "Admin",
    }
  }
}

pub fn role_rank(role: UserRole) -> u8 {
  match role {
    UserRole::Operator => 1,
    UserRole::Lead => 2,
    UserRole::Admin => 3,
  }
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

pub fn lookup_user_role(
  store: &ThermoStore,
  username: &str,
) -> Option<UserRole> {
  let clean = username.trim();
  if clean.is_empty() {
    return None;
  }
  store
    .users
    .iter()
    .find(|u| u.username.eq_ignore_ascii_case(clean))
    .map(|u| u.role)
}

pub fn require_permission(
  store: &ThermoStore,
  username: &str,
  perm: Permission,
) -> Result<UserRole, ApiError> {
  let Some(role) = lookup_user_role(store, username) else {
    return Err(ApiError {
      status: StatusCode::UNAUTHORIZED,
      code: "UNKNOWN_OPERATOR",
      message: "Operator account not found or revoked. Please sign in again."
        .into(),
    });
  };

  if role_has_permission(role, perm) {
    Ok(role)
  } else {
    Err(ApiError {
      status: StatusCode::FORBIDDEN,
      code: "INSUFFICIENT_ROLE",
      message: format!(
        "Role '{:?}' does not have permission for this action ({} required).",
        role,
        perm.required_role_hint()
      ),
    })
  }
}

pub fn validate_role_change(
  store: &ThermoStore,
  actor: &str,
  target_user: &str,
  new_role: UserRole,
) -> Result<UserRole, ApiError> {
  let actor_role = require_permission(store, actor, Permission::ManageUsers)?;

  let Some(old_role) = lookup_user_role(store, target_user) else {
    return Err(ApiError {
      status: StatusCode::NOT_FOUND,
      code: "USER_NOT_FOUND",
      message: "Target operator account not found.".into(),
    });
  };

  if actor.trim().eq_ignore_ascii_case(target_user.trim())
    && role_rank(new_role) < role_rank(actor_role)
  {
    return Err(ApiError {
      status: StatusCode::BAD_REQUEST,
      code: "SELF_DEMOTION_BLOCKED",
      message: "Admins cannot demote their own active account.".into(),
    });
  }

  if role_rank(old_role) >= role_rank(actor_role)
    && role_rank(new_role) < role_rank(old_role)
  {
    let admin_count = store
      .users
      .iter()
      .filter(|u| u.role == UserRole::Admin)
      .count();
    if admin_count <= 1 {
      return Err(ApiError {
        status: StatusCode::BAD_REQUEST,
        code: "LAST_ADMIN_LOCKOUT",
        message: "Cannot demote the last remaining Admin account.".into(),
      });
    }
  }

  Ok(old_role)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn permission_matrix_is_strict() {
    assert!(!role_has_permission(
      UserRole::Operator,
      Permission::DeleteRecords
    ));
    assert!(!role_has_permission(
      UserRole::Operator,
      Permission::ManageUsers
    ));
    assert!(role_has_permission(
      UserRole::Lead,
      Permission::DeleteRecords
    ));
    assert!(!role_has_permission(
      UserRole::Lead,
      Permission::ManageUsers
    ));
    assert!(role_has_permission(
      UserRole::Admin,
      Permission::ManageUsers
    ));
  }
}
