pub mod root;
pub mod users;
pub mod orders;
pub mod analytics;
pub mod notifications;
pub mod admin;

// Re-export all process handlers
pub use root::process_root_logic;
pub use users::process_users_logic;
pub use orders::process_orders_logic;
pub use analytics::process_analytics_logic;
pub use notifications::process_notifications_logic;
pub use admin::process_admin_logic;