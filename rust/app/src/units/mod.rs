//! Routes owned by Rust are registered before the fallback proxy; everything
//! else still goes to the original until its wave is ported (see rust/MAP.md).

use axum::Router;
use axum::routing::get;

use crate::batch_a;
use crate::batch_b;
use crate::batch_c;
use crate::batch_d;
use crate::batch_e;
use crate::batch_f;
use crate::batch_ml;
use crate::native;

pub fn router() -> Router {
    Router::new()
        .route("/health", get(native::health))
        .route("/api/health", get(native::health))
        .route("/api/app-info", get(native::app_info))
        .route("/api/settings/app-info", get(native::app_info))
        .route("/api/auth/login", axum::routing::post(native::login))
        .route("/api/auth/me", get(native::me))
        .route("/api/medicines", get(native::list_medicines))
        .route("/api/medicines/categories", get(native::categories))
        .route("/api/medicines/{medicine_id}", get(native::get_medicine))
        .route("/api/sales", get(batch_a::list_sales))
        .route("/api/sales/summary", get(batch_a::sales_summary))
        .route("/api/weather", get(batch_a::list_weather))
        .route("/api/weather/summary", get(batch_a::weather_summary))
        .route("/api/inventory", get(batch_a::list_inventory))
        .route("/api/inventory/summary", get(batch_a::inventory_summary))
        .route("/api/inventory/movements", get(batch_a::list_movements))
        .route("/api/users", get(batch_a::list_users))
        .route("/api/notifications", get(batch_a::list_notifications))
        .route("/api/activities", get(batch_a::list_activities))
        .route("/api/imports/history", get(batch_a::import_history))
        .route("/api/reports/types", get(batch_a::reports_types))
        .route("/api/reports/range", get(batch_a::reports_range))
        .route("/api/reports/summary", get(batch_e::reports_summary_full))
        .route("/api/predictions/options", get(batch_b::pred_options))
        .route("/api/predictions/latest", get(batch_b::pred_latest))
        .route("/api/predictions/history", get(batch_b::pred_history))
        .route("/api/predictions/comparison", get(batch_b::pred_comparison))
        .route(
            "/api/predictions/evaluations/summary",
            get(batch_b::pred_evaluations_summary),
        )
        .route(
            "/api/predictions/feature-importance",
            get(batch_b::pred_feature_importance),
        )
        .route("/api/predictions/series", get(batch_b::pred_series))
        .route(
            "/api/predictions/model/status",
            get(batch_b::pred_model_status),
        )
        .route("/api/settings", get(batch_b::get_settings))
        .route("/", get(batch_b::landing))
        .route("/api/dashboard/overview", get(batch_c::dashboard_overview))
        .route(
            "/api/auth/change-password",
            axum::routing::post(batch_d::change_password),
        )
        .route("/api/auth/logout", axum::routing::post(batch_d::logout))
        .route("/api/users", axum::routing::post(batch_d::create_user))
        .route(
            "/api/users/{user_id}",
            axum::routing::put(batch_d::update_user).delete(batch_d::delete_user),
        )
        .route(
            "/api/medicines",
            axum::routing::post(batch_d::create_medicine),
        )
        .route(
            "/api/medicines/{medicine_id}",
            axum::routing::put(batch_d::update_medicine).delete(batch_d::delete_medicine),
        )
        .route(
            "/api/sales/{sale_id}",
            get(batch_d::get_sale)
                .put(batch_d::update_sale)
                .delete(batch_d::delete_sale),
        )
        .route("/api/sales", axum::routing::post(batch_d::create_sale))
        .route("/api/weather", axum::routing::post(batch_d::create_weather))
        .route(
            "/api/weather/{weather_id}",
            axum::routing::put(batch_d::update_weather).delete(batch_d::delete_weather),
        )
        .route(
            "/api/inventory/{medicine_id}/adjust",
            axum::routing::post(batch_d::adjust_stock),
        )
        .route(
            "/api/inventory/{medicine_id}/history",
            get(batch_d::medicine_history),
        )
        .route(
            "/api/notifications/read-all",
            axum::routing::post(batch_d::mark_all_read),
        )
        .route(
            "/api/notifications/{notification_id}/read",
            axum::routing::post(batch_d::mark_read),
        )
        .route(
            "/api/settings/model",
            axum::routing::put(batch_d::update_model_settings),
        )
        .route(
            "/api/settings/procurement",
            axum::routing::put(batch_d::update_procurement_settings),
        )
        .route(
            "/api/settings/display",
            axum::routing::put(batch_d::update_display),
        )
        .route(
            "/api/settings/profile",
            axum::routing::put(batch_d::update_profile),
        )
        .route(
            "/api/settings/database/backups",
            get(batch_d::list_backups_endpoint),
        )
        .route(
            "/api/settings/database/backup",
            axum::routing::post(batch_d::create_backup),
        )
        .route(
            "/api/procurement/{recommendation_id}",
            get(batch_e::procurement_get),
        )
        .route(
            "/api/procurement/generate",
            axum::routing::post(batch_e::procurement_generate),
        )
        .route("/api/procurement/latest", get(batch_b::procurement_latest))
        .route("/api/procurement", get(batch_b::procurement_list))
        .route(
            "/api/procurement/{recommendation_id}/approve",
            axum::routing::post(batch_e::procurement_approve),
        )
        .route(
            "/api/procurement/{recommendation_id}/cancel",
            axum::routing::post(batch_e::procurement_cancel),
        )
        .route(
            "/api/procurement/{recommendation_id}/items/{item_id}",
            axum::routing::patch(batch_e::procurement_edit_item),
        )
        .route(
            "/api/procurement/{recommendation_id}/export",
            get(batch_e::procurement_export),
        )
        .route("/api/reports/export", get(batch_e::reports_export))
        .route("/api/sales/export", get(batch_e::sales_export))
        .route("/api/weather/export", get(batch_e::weather_export))
        .route("/api/inventory/export", get(batch_e::inventory_export))
        .route(
            "/api/predictions/{run_id}/export",
            get(batch_e::prediction_export),
        )
        .route(
            "/api/imports/template/{import_type}",
            get(batch_f::download_template),
        )
        .route(
            "/api/imports/preview",
            axum::routing::post(batch_f::preview_import),
        )
        .route(
            "/api/imports/commit",
            axum::routing::post(batch_f::commit_import),
        )
        .route(
            "/api/settings/database/restore",
            axum::routing::post(batch_f::restore_database),
        )
        .route(
            "/api/weather/bmkg/banjar",
            axum::routing::post(batch_f::bmkg_update),
        )
        .route(
            "/api/predictions/run",
            axum::routing::post(batch_ml::pred_run),
        )
        .route(
            "/api/predictions/train-all",
            axum::routing::post(batch_ml::pred_train_all),
        )
        .route("/api/docs", get(crate::native::docs_handler))
        .route("/api/redoc", get(crate::native::docs_handler))
        .route("/api/openapi.json", get(crate::native::openapi_handler))
        .fallback(crate::native::fallback_handler)
        .layer(axum::extract::DefaultBodyLimit::max(20 * 1024 * 1024))
}
