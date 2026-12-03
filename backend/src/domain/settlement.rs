use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveTime, TimeZone, Utc, Weekday};
use chrono_tz::Asia::Ho_Chi_Minh;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum SettlementStatus {
    Pending,
    Settled,
}

fn is_fixed_holiday(month: u32, day: u32) -> bool {
    matches!((month, day), (1, 1) | (4, 30) | (5, 1) | (9, 2) | (9, 3))
}

fn is_special_holiday(date: NaiveDate) -> bool {
    let y = date.year();
    let m = date.month();
    let d = date.day();
    matches!(
        (y, m, d),
        // 2025
        (2025, 1, 25)
            | (2025, 1, 27)
            | (2025, 1, 28)
            | (2025, 1, 29)
            | (2025, 1, 30)
            | (2025, 1, 31)
            | (2025, 2, 1)
            | (2025, 2, 2)
            | (2025, 2, 3)
            | (2025, 4, 7)
            | (2025, 4, 30)
            | (2025, 5, 1)
            | (2025, 5, 2)
            // 2026
            | (2026, 2, 14)
            | (2026, 2, 15)
            | (2026, 2, 16)
            | (2026, 2, 17)
            | (2026, 2, 18)
            | (2026, 2, 19)
            | (2026, 2, 20)
            | (2026, 3, 27)
            | (2026, 4, 30)
            | (2026, 5, 1)
            | (2026, 9, 2)
            | (2026, 9, 3)
            // 2027
            | (2027, 2, 5)
            | (2027, 2, 6)
            | (2027, 2, 7)
            | (2027, 2, 8)
            | (2027, 2, 9)
            | (2027, 2, 10)
            | (2027, 2, 11)
            | (2027, 4, 16)
            | (2027, 4, 30)
            | (2027, 5, 1)
            | (2027, 9, 2)
            | (2027, 9, 3)
            // 2028
            | (2028, 1, 25)
            | (2028, 1, 26)
            | (2028, 1, 27)
            | (2028, 1, 28)
            | (2028, 1, 29)
            | (2028, 1, 30)
            | (2028, 1, 31)
            | (2028, 4, 4)
            | (2028, 4, 29)
            | (2028, 4, 30)
            | (2028, 5, 1)
            | (2028, 9, 1)
            | (2028, 9, 2)
            // 2029
            | (2029, 2, 12)
            | (2029, 2, 13)
            | (2029, 2, 14)
            | (2029, 2, 15)
            | (2029, 2, 16)
            | (2029, 2, 17)
            | (2029, 2, 18)
            | (2029, 4, 24)
            | (2029, 4, 30)
            | (2029, 5, 1)
            | (2029, 9, 1)
            | (2029, 9, 2)
            | (2029, 9, 3)
    )
}

pub struct SettlementService;

impl SettlementService {
    pub fn is_trading_day(check_date: NaiveDate) -> bool {
        if matches!(check_date.weekday(), Weekday::Sat | Weekday::Sun) {
            return false;
        }
        if is_fixed_holiday(check_date.month(), check_date.day()) {
            return false;
        }
        if is_special_holiday(check_date) {
            return false;
        }
        true
    }

    pub fn get_next_trading_day(current_date: NaiveDate) -> NaiveDate {
        let mut candidate = current_date + Duration::days(1);
        while !Self::is_trading_day(candidate) {
            candidate += Duration::days(1);
        }
        candidate
    }

    pub fn calculate_settlement_date(trade_date: NaiveDate, cycle_days: u32) -> NaiveDate {
        let mut settled = trade_date;
        let mut added_days = 0;
        while added_days < cycle_days {
            settled += Duration::days(1);
            if Self::is_trading_day(settled) {
                added_days += 1;
            }
        }
        settled
    }

    pub fn get_settlement_exact_time(
        trade_date: NaiveDate,
        cycle_days: u32,
    ) -> DateTime<chrono_tz::Tz> {
        let settled_date = Self::calculate_settlement_date(trade_date, cycle_days);
        let naive = settled_date.and_time(NaiveTime::from_hms_opt(13, 0, 0).expect("valid 13:00:00"));
        Ho_Chi_Minh
            .from_local_datetime(&naive)
            .single()
            .expect("Asia/Ho_Chi_Minh has no DST ambiguity")
    }

    pub fn evaluate_settlement_status(
        trade_time: DateTime<Utc>,
        current_time: DateTime<Utc>,
        asset_type: &str,
    ) -> SettlementStatus {
        let upper = asset_type.to_uppercase();
        if upper == "FUTURES" || upper == "DERIVATIVE" {
            return SettlementStatus::Settled;
        }
        let trade_date = trade_time.with_timezone(&Ho_Chi_Minh).date_naive();
        let settlement_moment = Self::get_settlement_exact_time(trade_date, 2).with_timezone(&Utc);
        if current_time >= settlement_moment {
            SettlementStatus::Settled
        } else {
            SettlementStatus::Pending
        }
    }

    pub fn calculate_purchasing_power(
        settled_cash: f64,
        pending_cash: f64,
        margin_ratio: f64,
        advance_fee_rate: f64,
    ) -> BTreeMap<&'static str, f64> {
        let net_advanceable_cash = pending_cash * (1.0 - advance_fee_rate);
        let base_purchasing_power = (settled_cash + net_advanceable_cash) * margin_ratio;
        let round2 = |v: f64| (v * 100.0).round_ties_even() / 100.0;

        let mut out = BTreeMap::new();
        out.insert("settled_cash", round2(settled_cash));
        out.insert("pending_cash", round2(pending_cash));
        out.insert("net_advanceable_cash", round2(net_advanceable_cash));
        out.insert("total_purchasing_power", round2(base_purchasing_power.max(0.0)));
        out
    }
}

pub struct VietnamHolidayCalendar;

impl VietnamHolidayCalendar {
    pub fn is_holiday(check_date: NaiveDate) -> bool {
        !SettlementService::is_trading_day(check_date)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_t_plus_2_skips_weekend_and_tet() {
        let thursday = NaiveDate::from_ymd_opt(2026, 2, 12).unwrap();
        let settled = SettlementService::calculate_settlement_date(thursday, 2);
        // 2026-02-13 (Fri) is T+1; 14-20 Feb 2026 are Tet holidays; 21-22 Feb are weekend; 23 Feb (Mon) is T+2
        assert_eq!(settled, NaiveDate::from_ymd_opt(2026, 2, 23).unwrap());
    }

    #[test]
    fn test_derivatives_settled_immediately() {
        let now = Utc::now();
        assert_eq!(
            SettlementService::evaluate_settlement_status(now, now, "FUTURES"),
            SettlementStatus::Settled
        );
    }

    #[test]
    fn test_purchasing_power() {
        let pp = SettlementService::calculate_purchasing_power(100_000_000.0, 50_000_000.0, 1.0, 0.001);
        assert_eq!(pp["settled_cash"], 100_000_000.0);
        assert_eq!(pp["net_advanceable_cash"], 49_950_000.0);
        assert_eq!(pp["total_purchasing_power"], 149_950_000.0);
    }
}
