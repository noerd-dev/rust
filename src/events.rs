//! What happens to tenants (PHP `Noerd\Events\*`). Listen with
//! `events.listen(async |event: Event<TenantCreated>| …)` or a
//! `#[listener]`; every event is dispatched inside the tenant's context
//! ([`crate::tenancy::run`]), so [`crate::tenancy::current`] names it.

use laravel::event::Event;

use crate::models::NoerdTenant;

/// A tenant was created, with its default languages and countries.
#[derive(Clone, Debug, Event)]
pub struct TenantCreated {
    pub tenant_id: i64,
}

/// A tenant is about to be deleted: remove what belongs to it.
#[derive(Clone, Debug, Event)]
pub struct TenantDeleting {
    pub tenant: NoerdTenant,
}

/// A tenant was deleted (after the commit).
#[derive(Clone, Debug, Event)]
pub struct TenantDeleted {
    pub tenant_id: i64,
    pub tenant_name: String,
}

/// A tenant got the app `app_name`.
#[derive(Clone, Debug, Event)]
pub struct TenantAppAssigned {
    pub tenant_id: i64,
    pub app_name: String,
}

/// A tenant lost the app `app_name`.
#[derive(Clone, Debug, Event)]
pub struct TenantAppRemoved {
    pub tenant_id: i64,
    pub app_name: String,
}

/// A person became a member of a tenant.
#[derive(Clone, Debug, Event)]
pub struct TenantMemberAdded {
    pub tenant_id: i64,
    pub user_id: i64,
}

/// A person is no member of a tenant anymore.
#[derive(Clone, Debug, Event)]
pub struct TenantMemberRemoved {
    pub tenant_id: i64,
    pub user_id: i64,
}
