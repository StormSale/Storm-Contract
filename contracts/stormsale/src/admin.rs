use crate::errors::Error;
use crate::storage::{self, DataKey, RoleType};
use soroban_sdk::{symbol_short, Address, Env};

/// Verify the contract is not paused before state-mutating calls.
pub fn require_not_paused(env: &Env) -> Result<(), Error> {
    if storage::is_paused(env) {
        return Err(Error::ContractPaused);
    }
    Ok(())
}

/// Internal function to set a role in persistent storage (scalable across unbounded users).
pub fn grant_role_internal(env: &Env, target: &Address, role: RoleType) {
    storage::set_role(env, target, role);
}

/// Internal function to verify an account holds `required_role` (or `Admin`).
pub fn check_role(env: &Env, account: &Address, required_role: RoleType) -> Result<(), Error> {
    let role = storage::get_role(env, account);
    if role != required_role && role != RoleType::Admin {
        return Err(Error::Unauthorized);
    }
    Ok(())
}

pub fn init(env: Env, admin: Address, token: Address) -> Result<(), Error> {
    if env.storage().instance().has(&DataKey::Admin) {
        return Err(Error::AlreadyInitialized);
    }

    admin.require_auth();

    env.storage().instance().set(&DataKey::Admin, &admin);
    env.storage().instance().set(&DataKey::Token, &token);
    env.storage().instance().set(&DataKey::Paused, &false);
    env.storage().instance().set(&DataKey::CampaignCount, &0u32);
    env.storage().instance().set(&DataKey::SplitCount, &0u32);
    storage::extend_instance_ttl(&env);

    grant_role_internal(&env, &admin, RoleType::Admin);

    env.events().publish(
        (symbol_short!("system"), symbol_short!("init")),
        (admin, token),
    );

    Ok(())
}

pub fn grant_role(env: Env, admin: Address, target: Address, role: RoleType) -> Result<(), Error> {
    admin.require_auth();
    check_role(&env, &admin, RoleType::Admin)?;

    grant_role_internal(&env, &target, role);

    env.events().publish(
        (symbol_short!("role"), symbol_short!("granted")),
        (admin, target, role),
    );

    Ok(())
}

pub fn revoke_role(env: Env, admin: Address, target: Address) -> Result<(), Error> {
    admin.require_auth();
    check_role(&env, &admin, RoleType::Admin)?;

    if target == admin {
        return Err(Error::InvalidRoleTarget);
    }

    storage::remove_role(&env, &target);

    env.events().publish(
        (symbol_short!("role"), symbol_short!("revoked")),
        (admin, target),
    );

    Ok(())
}

pub fn transfer_admin(env: Env, current_admin: Address, new_admin: Address) -> Result<(), Error> {
    current_admin.require_auth();
    let stored_admin = storage::get_admin(&env).ok_or(Error::NotInitialized)?;
    if stored_admin != current_admin {
        return Err(Error::Unauthorized);
    }
    if new_admin == current_admin {
        return Err(Error::InvalidRoleTarget);
    }

    env.storage().instance().set(&DataKey::Admin, &new_admin);
    storage::extend_instance_ttl(&env);

    storage::remove_role(&env, &current_admin);
    grant_role_internal(&env, &new_admin, RoleType::Admin);

    env.events().publish(
        (symbol_short!("admin"), symbol_short!("rotated")),
        (current_admin, new_admin),
    );

    Ok(())
}

pub fn set_paused(env: Env, admin: Address, paused: bool) -> Result<(), Error> {
    admin.require_auth();
    check_role(&env, &admin, RoleType::Admin)?;

    storage::set_paused(&env, paused);

    env.events().publish(
        (symbol_short!("system"), symbol_short!("paused")),
        (admin, paused),
    );

    Ok(())
}
