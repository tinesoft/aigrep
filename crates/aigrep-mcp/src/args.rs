//! Checks of what a call passes, shared by the tools. Each refuses with a hint for fixing the
//! call, and reads codes and names whatever their case.

use aigrep_core::{HarnessId, Role};

/// The Harness whose code is `code`.
pub(crate) fn harness(code: &str) -> Result<HarnessId, String> {
    HarnessId::from_code(&code.to_lowercase()).ok_or_else(|| {
        let valid: Vec<&str> = HarnessId::ALL.iter().map(|h| h.code()).collect();
        format!(
            "`{code}` is not a harness code. Valid codes: {}",
            valid.join(", ")
        )
    })
}

/// The Role named `name`.
pub(crate) fn role(name: &str) -> Result<Role, String> {
    Role::from_name(&name.to_lowercase()).ok_or_else(|| {
        let valid: Vec<&str> = Role::ALL.iter().map(|r| r.name()).collect();
        format!("`{name}` is not a role. Valid roles: {}", valid.join(", "))
    })
}
