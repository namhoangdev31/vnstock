mod auth;
mod cli;
mod config;
mod db;
mod domain;
mod market_client;
mod routes;

use axum::{
    Router,
    routing::{get, patch, post},
};
use clap::Parser;
use sqlx::PgPool;
use std::sync::Arc;
use tokio::sync::RwLock;
use tower_http::cors::{Any, CorsLayer};
use tracing_subscriber::EnvFilter;

use crate::config::Settings;

#[derive(Clone)]
pub struct AppState {
    pub settings: Settings,
    pub db: PgPool,
    pub http: reqwest::Client,
    pub custom_weights: Arc<RwLock<Option<(f64, f64, f64)>>>,
    pub daemon: Arc<RwLock<routes::quant_daemon::DaemonRuntimeState>>,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .init();

    let cli = cli::Cli::parse();
    let settings = Settings::from_env()?;
    let db = db::create_pool(&settings.database_url, settings.db_pool_size).await?;

    if let Some(cmd) = cli.command {
        match cmd {
            cli::Commands::Serve => {}
            cli::Commands::Worker { once } => return cli::run_worker(&db, once).await,
            cli::Commands::Seed => return cli::run_seed(&db).await,
            cli::Commands::Cron { job } => return cli::run_cron(&db, job).await,
            cli::Commands::Ingest => return cli::run_ingest(&db).await,
            cli::Commands::BenchmarkScreener { iterations } => {
                return cli::run_benchmark_screener(&db, iterations).await;
            }
            cli::Commands::Migrate => return cli::run_migrations(&db).await,
        }
    }

    let http = reqwest::Client::builder().build()?;

    let state = AppState {
        settings: settings.clone(),
        db,
        http,
        custom_weights: Arc::new(RwLock::new(None)),
        daemon: Arc::new(RwLock::new(
            routes::quant_daemon::DaemonRuntimeState::default(),
        )),
    };

    let prefix = settings.api_v1_str.trim_end_matches('/');
    let app = Router::new()
        // System
        .route(
            &format!("{prefix}/utils/health-check/"),
            get(routes::system::health_check),
        )
        // Identity & Auth
        .route(
            &format!("{prefix}/login/access-token"),
            post(routes::identity::login_access_token),
        )
        .route(
            &format!("{prefix}/login/test-token"),
            post(routes::identity::test_token),
        )
        .route(
            &format!("{prefix}/users/"),
            get(routes::identity::read_users).post(routes::identity::create_user),
        )
        .route(
            &format!("{prefix}/users/me"),
            get(routes::identity::read_user_me)
                .patch(routes::identity::update_user_me)
                .delete(routes::identity::delete_user_me),
        )
        .route(
            &format!("{prefix}/users/me/password"),
            patch(routes::identity::update_password_me),
        )
        .route(
            &format!("{prefix}/users/{{user_id}}"),
            get(routes::identity::read_user_by_id)
                .patch(routes::identity::update_user)
                .delete(routes::identity::delete_user),
        )
        // Items
        .route(
            &format!("{prefix}/items/"),
            get(routes::items::read_items).post(routes::items::create_item),
        )
        .route(
            &format!("{prefix}/items/{{id}}"),
            get(routes::items::read_item)
                .put(routes::items::update_item)
                .delete(routes::items::delete_item),
        )
        // Simulation (Paper Trading)
        .route(
            &format!("{prefix}/simulation/portfolios"),
            get(routes::simulation::list_portfolios).post(routes::simulation::create_portfolio),
        )
        .route(
            &format!("{prefix}/simulation/portfolios/{{portfolio_id}}"),
            get(routes::simulation::get_portfolio),
        )
        .route(
            &format!("{prefix}/simulation/portfolios/{{portfolio_id}}/positions"),
            get(routes::simulation::list_positions),
        )
        .route(
            &format!("{prefix}/simulation/portfolios/{{portfolio_id}}/margin-status"),
            get(routes::simulation::get_margin_status),
        )
        .route(
            &format!("{prefix}/simulation/portfolios/{{portfolio_id}}/mark"),
            post(routes::simulation::mark_to_market),
        )
        .route(
            &format!("{prefix}/simulation/portfolios/{{portfolio_id}}/orders"),
            post(routes::simulation::place_order),
        )
        .route(
            &format!("{prefix}/simulation/orders"),
            get(routes::simulation::list_orders),
        )
        .route(
            &format!("{prefix}/simulation/orders/{{order_id}}/cancel"),
            post(routes::simulation::cancel_order),
        )
        .route(
            &format!("{prefix}/simulation/positions/{{position_id}}/close"),
            post(routes::simulation::close_position),
        )
        // iBoard
        .route(
            &format!("{prefix}/stock/iboard/indices"),
            get(routes::iboard::get_iboard_indices),
        )
        .route(
            &format!("{prefix}/stock/iboard/board"),
            get(routes::iboard::get_iboard_board),
        )
        .route(
            &format!("{prefix}/stock/iboard/candles/{{symbol}}"),
            get(routes::iboard::get_iboard_candles),
        )
        // Quant & Forecast
        .route(
            &format!("{prefix}/quant/engine1/technical/{{symbol}}"),
            get(routes::quant::get_engine1_technical),
        )
        .route(
            &format!("{prefix}/quant/engine2/flow-liquidity"),
            get(routes::quant::get_engine2_flow_liquidity),
        )
        .route(
            &format!("{prefix}/quant/engine3/basis-volatility"),
            get(routes::quant::get_engine3_basis_volatility),
        )
        .route(
            &format!("{prefix}/quant/ensemble/atc-forecast"),
            get(routes::quant::get_atc_forecast),
        )
        .route(
            &format!("{prefix}/quant/ensemble/next-day-forecast"),
            get(routes::quant::get_next_day_forecast),
        )
        .route(
            &format!("{prefix}/quant/ensemble/weights"),
            get(routes::quant::get_ensemble_weights).put(routes::quant::update_ensemble_weights),
        )
        .route(
            &format!("{prefix}/forecast"),
            get(routes::quant::list_forecasts).post(routes::quant::create_forecast),
        )
        .route(
            &format!("{prefix}/forecast/aggregate"),
            get(routes::quant::aggregate_forecasts),
        )
        .route(
            &format!("{prefix}/forecast/{{id}}"),
            get(routes::quant::get_forecast_by_id),
        )
        // Market Data
        .route(
            &format!("{prefix}/stock/symbols"),
            get(routes::market_data::list_symbols),
        )
        .route(
            &format!("{prefix}/stock/symbol/by-id/{{symbol_id}}"),
            get(routes::market_data::get_symbol_by_id),
        )
        .route(
            &format!("{prefix}/stock/index-constituents/{{group}}"),
            get(routes::market_data::get_index_constituents),
        )
        .route(
            &format!("{prefix}/stock/{{symbol}}/price/daily"),
            get(routes::market_data::get_daily_price),
        )
        .route(
            &format!("{prefix}/stock/{{symbol}}/related-assets"),
            get(routes::market_data::get_related_assets),
        )
        .route(
            &format!("{prefix}/stock/warrants"),
            get(routes::market_data::list_covered_warrants),
        )
        .route(
            &format!("{prefix}/stock/bonds"),
            get(routes::market_data::list_bonds),
        )
        .route(
            &format!("{prefix}/stock/sync/logs"),
            get(routes::market_data::list_sync_logs),
        )
        // Fundamental & Screener
        .route(
            &format!("{prefix}/stock/screener"),
            get(routes::fundamental::screen_stocks),
        )
        .route(
            &format!("{prefix}/stock/{{symbol}}/overview"),
            get(routes::fundamental::get_company_overview),
        )
        .route(
            &format!("{prefix}/stock/{{symbol}}/financials"),
            get(routes::fundamental::get_financials),
        )
        .route(
            &format!("{prefix}/stock/{{symbol}}/ratios"),
            get(routes::fundamental::get_financial_ratios),
        )
        .route(
            &format!("{prefix}/stock/{{symbol}}/shareholders"),
            get(routes::fundamental::get_shareholders),
        )
        .route(
            &format!("{prefix}/stock/{{symbol}}/officers"),
            get(routes::fundamental::get_officers),
        )
        .route(
            &format!("{prefix}/stock/{{symbol}}/financials/revisions"),
            get(routes::fundamental::get_financial_report_revisions),
        )
        .route(
            &format!("{prefix}/stock/{{symbol}}/financials/as-of"),
            get(routes::fundamental::get_point_in_time_financial_report),
        )
        // Batch 2: Identity remaining
        .route(
            &format!("{prefix}/login/social"),
            post(routes::identity::login_social),
        )
        .route(
            &format!("{prefix}/users/signup"),
            post(routes::identity::signup_user),
        )
        .route(
            &format!("{prefix}/password-recovery/{{email}}"),
            post(routes::identity::recover_password),
        )
        .route(
            &format!("{prefix}/reset-password/"),
            post(routes::identity::reset_password),
        )
        .route(
            &format!("{prefix}/password-recovery-html-content/{{email}}"),
            post(routes::identity::recover_password_html_content),
        )
        // Batch 2: Simulation remaining
        .route(
            &format!("{prefix}/simulation/settlement/process"),
            post(routes::simulation::process_settlement_batch),
        )
        .route(
            &format!("{prefix}/simulation/alpha/baskets"),
            get(routes::simulation::get_alpha_baskets),
        )
        .route(
            &format!("{prefix}/simulation/portfolios/{{portfolio_id}}/alpha/allocate"),
            post(routes::simulation::allocate_alpha_basket),
        )
        // Batch 2: Quant ensemble signal, forecast mutations, cockpit, governance, daemon
        .route(
            &format!("{prefix}/quant/ensemble/signal"),
            post(routes::quant::compute_ensemble_signal),
        )
        .route(
            &format!("{prefix}/forecast/{{forecast_id}}/resolve"),
            post(routes::quant::resolve_forecast),
        )
        .route(
            &format!("{prefix}/forecast/{{forecast_id}}/score"),
            post(routes::quant::score_forecast),
        )
        .route(
            &format!("{prefix}/quant/cockpit/derivatives"),
            get(routes::quant_cockpit::derivatives_snapshot),
        )
        .route(
            &format!("{prefix}/quant/cockpit/flow-radar"),
            get(routes::quant_cockpit::flow_radar_snapshot),
        )
        .route(
            &format!("{prefix}/quant/cockpit/prediction"),
            get(routes::quant_cockpit::prediction_snapshot),
        )
        .route(
            &format!("{prefix}/quant/versions"),
            get(routes::quant_governance::list_versions),
        )
        .route(
            &format!("{prefix}/quant/recalibrate/auto-run"),
            post(routes::quant_governance::auto_recalibrate),
        )
        .route(
            &format!("{prefix}/quant/versions/{{version_tag}}/rollback"),
            post(routes::quant_governance::rollback_version),
        )
        .route(
            &format!("{prefix}/quant/circuit-breaker/reset"),
            post(routes::quant_governance::reset_circuit_breaker),
        )
        .route(
            &format!("{prefix}/quant/daemon/status"),
            get(routes::quant_daemon::get_daemon_status),
        )
        .route(
            &format!("{prefix}/quant/daemon/pause"),
            post(routes::quant_daemon::pause_daemon),
        )
        .route(
            &format!("{prefix}/quant/daemon/resume"),
            post(routes::quant_daemon::resume_daemon),
        )
        .route(
            &format!("{prefix}/quant/daemon/trigger"),
            post(routes::quant_daemon::trigger_daemon_cycle),
        )
        .route(
            &format!("{prefix}/quant/daemon/trigger_once"),
            post(routes::quant_daemon::trigger_daemon_cycle),
        )
        .route(
            &format!("{prefix}/quant/daemon/trigger-cycle"),
            post(routes::quant_daemon::trigger_daemon_cycle),
        )
        .route(
            &format!("{prefix}/quant/daemon/start"),
            post(routes::quant_daemon::start_daemon),
        )
        .route(
            &format!("{prefix}/quant/daemon/stop"),
            post(routes::quant_daemon::stop_daemon),
        )
        .route(
            &format!("{prefix}/quant/daemon/break-lease"),
            post(routes::quant_daemon::break_daemon_lease),
        )
        // Batch 3: iBoard remaining + WebSocket, DNSE, Vnstock
        .route(
            &format!("{prefix}/stock/iboard/stock-detail/{{symbol}}"),
            get(routes::iboard::get_iboard_stock_detail),
        )
        .route(
            &format!("{prefix}/stock/iboard/market-pulse"),
            get(routes::iboard::get_iboard_market_pulse),
        )
        .route(
            &format!("{prefix}/stock/iboard/news"),
            get(routes::iboard::get_iboard_news),
        )
        .route(
            &format!("{prefix}/stock/iboard/market-breadth/{{index_code}}"),
            get(routes::iboard::get_iboard_market_breadth),
        )
        .route(
            &format!("{prefix}/stock/iboard/market-breadth/{{index_code}}/detail"),
            get(routes::iboard::get_iboard_market_breadth_detail),
        )
        .route(
            &format!("{prefix}/stock/iboard/put-through"),
            get(routes::iboard::get_iboard_put_through),
        )
        .route(
            &format!("{prefix}/stock/iboard/ws"),
            get(routes::iboard::iboard_ws_handler),
        )
        .route(
            &format!("{prefix}/dnse/price/ohlc"),
            get(routes::dnse::get_dnse_ohlc),
        )
        .route(
            &format!("{prefix}/dnse/market-breadth/{{index_code}}"),
            get(routes::dnse::get_dnse_market_breadth),
        )
        .route(
            &format!("{prefix}/vnstock"),
            get(routes::vnstock::get_vnstock_symbols),
        )
        .route(
            &format!("{prefix}/vnstock/"),
            get(routes::vnstock::get_vnstock_symbols),
        )
        .route(
            &format!("{prefix}/vnstock/sources"),
            get(routes::vnstock::get_vnstock_sources),
        )
        .route(
            &format!("{prefix}/vnstock/capabilities"),
            get(routes::vnstock::get_vnstock_capabilities),
        )
        .route(
            &format!("{prefix}/vnstock/capabilities/{{key}}"),
            get(routes::vnstock::get_vnstock_capability_detail),
        )
        .route(
            &format!("{prefix}/vnstock/python-status"),
            get(routes::vnstock::get_python_bridge_status),
        )
        .route(
            &format!("{prefix}/vnstock/live/symbols"),
            get(routes::vnstock::get_vnstock_live_symbols),
        )
        .route(
            &format!("{prefix}/vnstock/live/quote/{{symbol}}"),
            get(routes::vnstock::get_vnstock_live_quote),
        )
        .layer(
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods(Any)
                .allow_headers(Any),
        )
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(&settings.listen_addr).await?;
    tracing::info!("Axum front door listening on {}", settings.listen_addr);
    axum::serve(listener, app).await?;
    Ok(())
}
