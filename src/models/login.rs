use laravel::model::model;
use laravel::time::Timestamp;

/// One sign-in of a user, for the login history.
#[model]
pub struct NoerdLogin {
    pub id: i64,
    pub user_id: i64,
    pub impersonated_by_id: Option<i64>,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    #[default]
    pub remember: bool,
    pub created_at: Option<Timestamp>,
}
