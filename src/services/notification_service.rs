use log::info;
use tracing::instrument;

pub struct NotificationService;

impl NotificationService {
    /// Send notification
    #[instrument(
        name = "notification_service.send_notification",
        fields(
            user.id = %user_id,
            tenant.id = %tenant_id,
            notification.type = "general",
            notification.sent = tracing::field::Empty,
            span.kind = "server"
        )
    )]
    pub fn send_notification(user_id: &str, tenant_id: &str, message: &str) {
        info!("NOTIFICATION: Sending to user {} in tenant {}: {}", user_id, tenant_id, message);
        // 実際にはSNS、SES、EventBridgeなどを使用
        tracing::Span::current().record("notification.sent", true);
    }
    
    /// Send error notification
    #[instrument(
        name = "notification_service.send_error_notification",
        fields(
            tenant.id = %tenant_id,
            notification.type = "error",
            notification.sent = tracing::field::Empty,
            span.kind = "server"
        )
    )]
    pub fn send_error_notification(tenant_id: &str, error_message: &str) {
        info!("ERROR NOTIFICATION: Sending to tenant {}: {}", tenant_id, error_message);
        Self::send_notification("admin", tenant_id, &format!("ERROR: {}", error_message));
        tracing::Span::current().record("notification.sent", true);
    }
    
    /// Send success notification
    #[instrument(
        name = "notification_service.send_success_notification",
        fields(
            user.id = %user_id,
            tenant.id = %tenant_id,
            action = %action,
            notification.type = "success",
            notification.sent = tracing::field::Empty,
            span.kind = "server"
        )
    )]
    pub fn send_success_notification(user_id: &str, tenant_id: &str, action: &str) {
        info!("SUCCESS NOTIFICATION: Sending to user {} in tenant {} for action: {}", user_id, tenant_id, action);
        Self::send_notification(
            user_id, 
            tenant_id, 
            &format!("Action '{}' completed successfully", action)
        );
        tracing::Span::current().record("notification.sent", true);
    }
}
