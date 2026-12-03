-- Initial SQLx migration matching the existing Vistocks PostgreSQL schema.
-- All statements are idempotent (IF NOT EXISTS) so it can safely run against
-- databases previously initialized by Alembic or fresh databases.

CREATE TABLE IF NOT EXISTS "user" (
    id UUID PRIMARY KEY,
    email VARCHAR(255) NOT NULL UNIQUE,
    is_active BOOLEAN NOT NULL DEFAULT true,
    is_superuser BOOLEAN NOT NULL DEFAULT false,
    full_name VARCHAR(255),
    hashed_password VARCHAR NOT NULL,
    created_at TIMESTAMPTZ DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS item (
    id UUID PRIMARY KEY,
    title VARCHAR(255) NOT NULL,
    description VARCHAR(255),
    owner_id UUID NOT NULL REFERENCES "user"(id) ON DELETE CASCADE,
    created_at TIMESTAMPTZ DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS stock_symbol (
    id UUID PRIMARY KEY,
    symbol VARCHAR(20) NOT NULL UNIQUE,
    organ_name VARCHAR(255),
    exchange VARCHAR(20) NOT NULL DEFAULT 'HOSE',
    asset_type VARCHAR(32) NOT NULL DEFAULT 'stock',
    icb_code VARCHAR(32),
    icb_name2 VARCHAR(255),
    is_active BOOLEAN NOT NULL DEFAULT true,
    created_at TIMESTAMPTZ DEFAULT NOW(),
    updated_at TIMESTAMPTZ DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS stock_ohlcv_daily (
    id UUID PRIMARY KEY,
    symbol VARCHAR(20) NOT NULL,
    trading_date DATE NOT NULL,
    open DOUBLE PRECISION NOT NULL,
    high DOUBLE PRECISION NOT NULL,
    low DOUBLE PRECISION NOT NULL,
    close DOUBLE PRECISION NOT NULL,
    volume BIGINT NOT NULL DEFAULT 0,
    value DOUBLE PRECISION DEFAULT 0,
    UNIQUE(symbol, trading_date)
);
CREATE INDEX IF NOT EXISTS ix_stock_ohlcv_daily_sym_date ON stock_ohlcv_daily (symbol, trading_date DESC);

CREATE TABLE IF NOT EXISTS stock_ohlcv_intraday (
    id UUID PRIMARY KEY,
    symbol VARCHAR(20) NOT NULL,
    timestamp TIMESTAMPTZ NOT NULL,
    timeframe VARCHAR(10) NOT NULL DEFAULT '1m',
    open DOUBLE PRECISION NOT NULL,
    high DOUBLE PRECISION NOT NULL,
    low DOUBLE PRECISION NOT NULL,
    close DOUBLE PRECISION NOT NULL,
    volume BIGINT NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS ix_stock_ohlcv_intraday_sym_tf_ts ON stock_ohlcv_intraday (symbol, timeframe, timestamp DESC);

CREATE TABLE IF NOT EXISTS stock_tick_intraday (
    id UUID PRIMARY KEY,
    symbol VARCHAR(20) NOT NULL,
    matched_at TIMESTAMPTZ NOT NULL,
    price DOUBLE PRECISION NOT NULL,
    volume BIGINT NOT NULL,
    match_type VARCHAR(20)
);
CREATE INDEX IF NOT EXISTS ix_stock_tick_intraday_sym_ts ON stock_tick_intraday (symbol, matched_at DESC);

CREATE TABLE IF NOT EXISTS index_constituent (
    id UUID PRIMARY KEY,
    index_code VARCHAR(32) NOT NULL,
    symbol VARCHAR(20) NOT NULL,
    weight DOUBLE PRECISION,
    updated_at TIMESTAMPTZ DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS data_sync_log (
    id UUID PRIMARY KEY,
    job_name VARCHAR(128) NOT NULL,
    symbol VARCHAR(20),
    status VARCHAR(32) NOT NULL,
    records_synced INTEGER NOT NULL DEFAULT 0,
    error_message TEXT,
    started_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    completed_at TIMESTAMPTZ
);

CREATE TABLE IF NOT EXISTS derivative_contract (
    id UUID PRIMARY KEY,
    symbol VARCHAR(20) NOT NULL UNIQUE,
    underlying VARCHAR(20) NOT NULL DEFAULT 'VN30',
    expiry_date DATE,
    multiplier DOUBLE PRECISION NOT NULL DEFAULT 100000.0
);

CREATE TABLE IF NOT EXISTS covered_warrant (
    id UUID PRIMARY KEY,
    symbol VARCHAR(20) NOT NULL UNIQUE,
    underlying_symbol VARCHAR(20) NOT NULL,
    issuer VARCHAR(64),
    exercise_price DOUBLE PRECISION,
    maturity_date DATE
);

CREATE TABLE IF NOT EXISTS bond_specification (
    id UUID PRIMARY KEY,
    symbol VARCHAR(20) NOT NULL UNIQUE,
    issuer VARCHAR(255),
    coupon_rate DOUBLE PRECISION,
    maturity_date DATE
);

CREATE TABLE IF NOT EXISTS forecast_journal (
    id UUID PRIMARY KEY,
    symbol VARCHAR(20) NOT NULL,
    horizon VARCHAR(32) NOT NULL,
    predicted_at TIMESTAMPTZ NOT NULL,
    predicted_value DOUBLE PRECISION,
    predicted_direction VARCHAR(32) NOT NULL DEFAULT 'NEUTRAL',
    predicted_probability DOUBLE PRECISION,
    predicted_price_low DOUBLE PRECISION,
    predicted_price_high DOUBLE PRECISION,
    engine_weights JSONB NOT NULL DEFAULT '{}'::jsonb,
    model_version VARCHAR(64) NOT NULL,
    parameter_snapshot JSONB NOT NULL DEFAULT '{}'::jsonb,
    actual_value DOUBLE PRECISION,
    actual_direction VARCHAR(32),
    realized_at TIMESTAMPTZ,
    error DOUBLE PRECISION,
    score DOUBLE PRECISION,
    directional_correct BOOLEAN,
    brier_score DOUBLE PRECISION,
    absolute_error DOUBLE PRECISION,
    status VARCHAR(32) NOT NULL DEFAULT 'pending',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS ix_forecast_journal_sym_pred ON forecast_journal (symbol, predicted_at DESC);

CREATE TABLE IF NOT EXISTS model_version_snapshot (
    id UUID PRIMARY KEY,
    version_tag VARCHAR(64) NOT NULL UNIQUE,
    w1 DOUBLE PRECISION NOT NULL DEFAULT 0.33,
    w2 DOUBLE PRECISION NOT NULL DEFAULT 0.33,
    w3 DOUBLE PRECISION NOT NULL DEFAULT 0.34,
    parameter_snapshot JSONB NOT NULL DEFAULT '{}'::jsonb,
    is_active BOOLEAN NOT NULL DEFAULT false,
    auto_promoted BOOLEAN NOT NULL DEFAULT false,
    auto_promotion_enabled BOOLEAN NOT NULL DEFAULT true,
    circuit_breaker_tripped BOOLEAN NOT NULL DEFAULT false,
    promoted_at TIMESTAMPTZ,
    rolled_back_at TIMESTAMPTZ,
    rollback_reason TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS macro_indicator (
    id UUID PRIMARY KEY,
    recorded_date DATE NOT NULL,
    indicator_name VARCHAR(64) NOT NULL,
    value DOUBLE PRECISION NOT NULL,
    unit VARCHAR(32)
);

CREATE TABLE IF NOT EXISTS tick_flow_aggregated (
    id UUID PRIMARY KEY,
    symbol VARCHAR(20) NOT NULL,
    interval_start TIMESTAMPTZ NOT NULL,
    aggressive_buy_volume DOUBLE PRECISION NOT NULL DEFAULT 0,
    aggressive_sell_volume DOUBLE PRECISION NOT NULL DEFAULT 0,
    volume_delta DOUBLE PRECISION NOT NULL DEFAULT 0,
    vwap DOUBLE PRECISION
);

CREATE TABLE IF NOT EXISTS institutional_flow (
    id UUID PRIMARY KEY,
    trading_date DATE NOT NULL,
    symbol VARCHAR(20),
    foreign_net_value DOUBLE PRECISION,
    proprietary_net_value DOUBLE PRECISION
);

CREATE TABLE IF NOT EXISTS market_breadth (
    id UUID PRIMARY KEY,
    trading_date DATE NOT NULL,
    exchange VARCHAR(20) NOT NULL DEFAULT 'HOSE',
    advancing INTEGER NOT NULL DEFAULT 0,
    declining INTEGER NOT NULL DEFAULT 0,
    unchanged INTEGER NOT NULL DEFAULT 0,
    ad_ratio DOUBLE PRECISION
);

CREATE TABLE IF NOT EXISTS signal_log (
    id UUID PRIMARY KEY,
    symbol VARCHAR(20) NOT NULL,
    signal_type VARCHAR(32) NOT NULL,
    strength DOUBLE PRECISION,
    action_price DOUBLE PRECISION,
    stop_loss DOUBLE PRECISION,
    take_profit DOUBLE PRECISION,
    metadata_info JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS daemon_session_log (
    id UUID PRIMARY KEY,
    session_phase VARCHAR(64) NOT NULL,
    status VARCHAR(32) NOT NULL,
    metadata_info JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS simulation_portfolio (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES "user"(id) ON DELETE CASCADE,
    name VARCHAR(128) NOT NULL,
    initial_capital DOUBLE PRECISION NOT NULL,
    cash_balance DOUBLE PRECISION NOT NULL,
    margin_used DOUBLE PRECISION NOT NULL DEFAULT 0,
    equity DOUBLE PRECISION NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS simulation_order (
    id UUID PRIMARY KEY,
    portfolio_id UUID NOT NULL REFERENCES simulation_portfolio(id) ON DELETE CASCADE,
    symbol VARCHAR(20) NOT NULL,
    side VARCHAR(16) NOT NULL,
    order_type VARCHAR(16) NOT NULL,
    quantity BIGINT NOT NULL,
    price DOUBLE PRECISION NOT NULL,
    stop_price DOUBLE PRECISION,
    status VARCHAR(32) NOT NULL,
    filled_quantity BIGINT NOT NULL DEFAULT 0,
    filled_price DOUBLE PRECISION,
    fee DOUBLE PRECISION NOT NULL DEFAULT 0,
    tax DOUBLE PRECISION NOT NULL DEFAULT 0,
    reject_reason TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS simulation_position (
    id UUID PRIMARY KEY,
    portfolio_id UUID NOT NULL REFERENCES simulation_portfolio(id) ON DELETE CASCADE,
    symbol VARCHAR(20) NOT NULL,
    side VARCHAR(16) NOT NULL,
    quantity BIGINT NOT NULL,
    entry_price DOUBLE PRECISION NOT NULL,
    current_price DOUBLE PRECISION NOT NULL,
    unrealized_pnl DOUBLE PRECISION NOT NULL DEFAULT 0,
    realized_pnl DOUBLE PRECISION NOT NULL DEFAULT 0,
    margin_required DOUBLE PRECISION NOT NULL DEFAULT 0,
    status VARCHAR(32) NOT NULL DEFAULT 'OPEN',
    settlement_date TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS simulation_trade (
    id UUID PRIMARY KEY,
    portfolio_id UUID NOT NULL REFERENCES simulation_portfolio(id) ON DELETE CASCADE,
    order_id UUID,
    symbol VARCHAR(20) NOT NULL,
    side VARCHAR(16) NOT NULL,
    quantity BIGINT NOT NULL,
    price DOUBLE PRECISION NOT NULL,
    fee DOUBLE PRECISION NOT NULL DEFAULT 0,
    tax DOUBLE PRECISION NOT NULL DEFAULT 0,
    realized_pnl DOUBLE PRECISION NOT NULL DEFAULT 0,
    executed_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS simulation_equity_settlement (
    id UUID PRIMARY KEY,
    portfolio_id UUID NOT NULL REFERENCES simulation_portfolio(id) ON DELETE CASCADE,
    order_id UUID,
    symbol VARCHAR(20) NOT NULL,
    side VARCHAR(16) NOT NULL,
    quantity BIGINT NOT NULL DEFAULT 0,
    cash_delta DOUBLE PRECISION NOT NULL DEFAULT 0,
    settlement_at TIMESTAMPTZ NOT NULL,
    status VARCHAR(32) NOT NULL DEFAULT 'PENDING_T2',
    settled_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS company_profile (
    id UUID PRIMARY KEY,
    symbol VARCHAR(20) NOT NULL UNIQUE,
    overview JSONB NOT NULL DEFAULT '{}'::jsonb,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS financial_report (
    id UUID PRIMARY KEY,
    symbol VARCHAR(20) NOT NULL,
    report_type VARCHAR(32) NOT NULL,
    period VARCHAR(16) NOT NULL,
    fiscal_year INTEGER NOT NULL,
    fiscal_quarter INTEGER NOT NULL DEFAULT 0,
    data JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS financial_report_revision (
    id UUID PRIMARY KEY,
    symbol VARCHAR(20) NOT NULL,
    report_type VARCHAR(32) NOT NULL,
    fiscal_year INTEGER NOT NULL,
    fiscal_quarter INTEGER NOT NULL DEFAULT 0,
    revision_no INTEGER NOT NULL DEFAULT 1,
    published_at TIMESTAMPTZ NOT NULL,
    data JSONB NOT NULL DEFAULT '{}'::jsonb
);

CREATE TABLE IF NOT EXISTS financial_ratio (
    id UUID PRIMARY KEY,
    symbol VARCHAR(20) NOT NULL,
    fiscal_year INTEGER NOT NULL,
    fiscal_quarter INTEGER NOT NULL DEFAULT 0,
    pe DOUBLE PRECISION,
    pb DOUBLE PRECISION,
    roe DOUBLE PRECISION,
    roa DOUBLE PRECISION,
    debt_to_equity DOUBLE PRECISION,
    eps DOUBLE PRECISION
);

CREATE TABLE IF NOT EXISTS company_shareholder (
    id UUID PRIMARY KEY,
    symbol VARCHAR(20) NOT NULL,
    shareholder_name VARCHAR(255) NOT NULL,
    shares BIGINT,
    ownership_percent DOUBLE PRECISION
);

CREATE TABLE IF NOT EXISTS company_officer (
    id UUID PRIMARY KEY,
    symbol VARCHAR(20) NOT NULL,
    officer_name VARCHAR(255) NOT NULL,
    position VARCHAR(255)
);

CREATE TABLE IF NOT EXISTS screener_snapshot (
    id UUID PRIMARY KEY,
    symbol VARCHAR(20) NOT NULL UNIQUE,
    exchange VARCHAR(20) NOT NULL,
    icb_name2 VARCHAR(255),
    close_price DOUBLE PRECISION,
    volume BIGINT,
    market_cap DOUBLE PRECISION,
    pe DOUBLE PRECISION,
    pb DOUBLE PRECISION,
    roe DOUBLE PRECISION,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
