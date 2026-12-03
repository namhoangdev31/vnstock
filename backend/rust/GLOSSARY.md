# Domain Glossary — `backend` → Rust

| Python Term / Symbol | Meaning | Rust Module / Type |
| --- | --- | --- |
| `VN_TZ` (`Asia/Ho_Chi_Minh`) | Vietnam timezone (UTC+7) | `chrono_tz::Asia::Ho_Chi_Minh` |
| `VN30F1M` | 1-month rolling VN30 index futures contract | `Symbol::VN30F1M` / `&str` |
| `ATO` / `ATC` | Opening (09:00-09:15) / Closing (14:30-14:45) call auctions | `MarketSession::Ato` / `MarketSession::Atc` |
| `T+2` | Vietnam equity settlement cycle (shares/cash settle afternoon T+2) | `SettlementCycle::TPlus2` |
| `PaperPortfolio` / `PaperOrder` | Isolated paper-trading simulation entities | `simulation::PaperPortfolio` / `simulation::PaperOrder` |
| `ForecastJournal` | Persistent ledger of forecasts and realized outcomes | `quant::ForecastJournal` |
| `CurrentUser` | Authenticated JWT user dependency | `identity::CurrentUser` (Axum extractor) |
