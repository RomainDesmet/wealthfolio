//! The treasury report: the tracked accounts' balance from the engine's valuations, its
//! change explained by the spending report's own flows, and what those leave unexplained.
#![allow(clippy::unwrap_used, clippy::panic, reason = "test code")]
mod common;

use std::sync::Arc;

use diesel::connection::SimpleConnection;
use wealthfolio_core::fx::{FxService, FxServiceTrait};
use wealthfolio_core::taxonomies::TaxonomyService;
use wealthfolio_spending::analytics::{AnalyticsService, ReportRequest};
use wealthfolio_spending::events::EventsService;
use wealthfolio_spending::settings::{SpendingSettingsService, SpendingSettingsUpdate};
use wealthfolio_spending::treasury::{
    LiquidityLevel, TreasuryFlows, TreasuryReport, TreasuryRequest, TreasuryService,
    TreasurySettingsUpdate, TreasuryTransfer,
};
use wealthfolio_storage_sqlite::accounts::AccountRepository;
use wealthfolio_storage_sqlite::activities::ActivityRepository;
use wealthfolio_storage_sqlite::db;
use wealthfolio_storage_sqlite::fx::FxRepository;
use wealthfolio_storage_sqlite::portfolio::valuation::ValuationRepository;
use wealthfolio_storage_sqlite::spending::activity_assignments::ActivityTaxonomyAssignmentRepository;
use wealthfolio_storage_sqlite::spending::activity_events::ActivityEventsRepository;
use wealthfolio_storage_sqlite::spending::activity_splits::ActivitySplitRepository;
use wealthfolio_storage_sqlite::spending::events::{EventTypesRepository, EventsRepository};
use wealthfolio_storage_sqlite::spending::payees::PayeeRepository;
use wealthfolio_storage_sqlite::spending::settings::SpendingSettingsRepository;
use wealthfolio_storage_sqlite::spending::subscriptions::SubscriptionRepository;
use wealthfolio_storage_sqlite::taxonomies::TaxonomyRepository;

const SPENDING: &str = "spending_categories";
const TIMEZONE: &str = "Europe/Paris";
// June and July 2026, local days in Paris.
const START: &str = "2026-05-31T22:00:00Z";
const END: &str = "2026-07-31T21:59:59Z";

struct Fixture {
    pool: Arc<db::DbPool>,
    treasury: Arc<TreasuryService>,
    fx: Arc<FxService>,
    analytics: AnalyticsService,
    _dir: common::TestDir,
}

impl Fixture {
    async fn new() -> Self {
        let dir = common::TestDir::new();
        let access = db::DbAccess::plaintext(dir.path().join("app.db").to_str().unwrap());
        access.prepare().unwrap();
        access.run_migrations().unwrap();
        let pool = access.create_pool().unwrap();
        let writer = db::write_actor::spawn_writer((*pool).clone()).unwrap();
        let settings_repo = Arc::new(SpendingSettingsRepository::new(
            pool.clone(),
            writer.clone(),
        ));
        let settings = Arc::new(SpendingSettingsService::new(settings_repo.clone()));
        let activity_repo = Arc::new(ActivityRepository::new(pool.clone(), writer.clone()));
        let account_repo = Arc::new(AccountRepository::new(pool.clone(), writer.clone()));
        let assignment_repo = Arc::new(ActivityTaxonomyAssignmentRepository::new(
            pool.clone(),
            writer.clone(),
        ));
        let split_repo = Arc::new(ActivitySplitRepository::new(pool.clone(), writer.clone()));
        let taxonomy = Arc::new(TaxonomyService::new(Arc::new(TaxonomyRepository::new(
            pool.clone(),
            writer.clone(),
        ))));
        let fx = Arc::new(FxService::new(Arc::new(FxRepository::new(
            pool.clone(),
            writer.clone(),
        ))));
        let activity_events = Arc::new(ActivityEventsRepository::new(pool.clone(), writer.clone()));
        let events = Arc::new(EventsService::new(
            Arc::new(EventTypesRepository::new(pool.clone(), writer.clone())),
            Arc::new(EventsRepository::new(pool.clone(), writer.clone())),
            activity_repo.clone(),
            activity_events.clone(),
        ));
        let analytics = AnalyticsService::new(
            activity_repo.clone(),
            account_repo.clone(),
            assignment_repo.clone(),
            split_repo.clone(),
            settings.clone(),
            taxonomy.clone(),
            events,
            fx.clone(),
            activity_events,
            Arc::new(PayeeRepository::new(pool.clone(), writer.clone())),
        );
        let treasury = Arc::new(TreasuryService::new(
            activity_repo,
            account_repo,
            assignment_repo,
            split_repo,
            settings.clone(),
            settings_repo,
            taxonomy,
            fx.clone(),
            Arc::new(ValuationRepository::new(pool.clone(), writer.clone())),
            Arc::new(PayeeRepository::new(pool.clone(), writer.clone())),
            Arc::new(SubscriptionRepository::new(pool.clone(), writer.clone())),
        ));
        let fixture = Self {
            pool,
            treasury,
            fx,
            analytics,
            _dir: dir,
        };
        // Two tracked spending accounts and a brokerage account outside the spending set.
        fixture.seed(
            "INSERT INTO accounts (id,name,account_type,currency,is_default,is_active,created_at,updated_at,is_archived,tracking_mode) VALUES
              ('checking','Checking','CASH','EUR',0,1,CURRENT_TIMESTAMP,CURRENT_TIMESTAMP,0,'TRANSACTIONS'),
              ('cash-savings','Cash savings','CASH','EUR',0,1,CURRENT_TIMESTAMP,CURRENT_TIMESTAMP,0,'TRANSACTIONS'),
              ('brokerage','Brokerage','SECURITIES','EUR',0,1,CURRENT_TIMESTAMP,CURRENT_TIMESTAMP,0,'TRANSACTIONS');",
        );
        settings
            .update(SpendingSettingsUpdate {
                enabled: Some(true),
                account_ids: Some(vec!["checking".into(), "cash-savings".into()]),
                excluded_category_ids: Some(vec!["cat_travel".into()]),
                saved_filters: None,
            })
            .await
            .unwrap();
        fixture
    }

    fn seed(&self, sql: &str) {
        db::get_connection(&self.pool)
            .unwrap()
            .batch_execute(sql)
            .unwrap();
    }

    #[allow(clippy::too_many_arguments)]
    fn activity(
        &self,
        id: &str,
        account_id: &str,
        activity_type: &str,
        subtype: Option<&str>,
        status: &str,
        date: &str,
        amount: &str,
        fee: &str,
        group: Option<&str>,
        category_id: Option<&str>,
    ) {
        let subtype = subtype.map_or("NULL".to_string(), |s| format!("'{s}'"));
        let group = group.map_or("NULL".to_string(), |g| format!("'{g}'"));
        self.seed(&format!(
            "INSERT INTO activities (id,account_id,activity_type,subtype,status,activity_date,amount,fee,currency,source_system,source_group_id,is_user_modified,needs_review,created_at,updated_at)
             VALUES ('{id}','{account_id}','{activity_type}',{subtype},'{status}','{date}','{amount}','{fee}','EUR','MANUAL',{group},0,0,CURRENT_TIMESTAMP,CURRENT_TIMESTAMP);"
        ));
        if let Some(category_id) = category_id {
            self.seed(&format!(
                "INSERT INTO activity_taxonomy_assignments (id,activity_id,taxonomy_id,category_id,weight,source,created_at,updated_at)
                 VALUES ('asg-{id}','{id}','{SPENDING}','{category_id}',10000,'manual',CURRENT_TIMESTAMP,CURRENT_TIMESTAMP);"
            ));
        }
    }

    /// The engine's day-end cash of an account, as `daily_account_valuation` stores it.
    fn cash(&self, account_id: &str, date: &str, balance: &str) {
        self.seed(&format!(
            "INSERT INTO daily_account_valuation (id,account_id,valuation_date,account_currency,base_currency,fx_rate_to_base,cash_balance,investment_market_value,total_value,cost_basis,net_contribution,cash_balance_base,investment_market_value_base,total_value_base,cost_basis_base,net_contribution_base,external_inflow_base,external_outflow_base,external_flow_source,performance_eligible_value_base,value_status,basis_status,calculated_at)
             VALUES ('{account_id}_{date}','{account_id}','{date}','EUR','EUR','1','{balance}','0','{balance}','0','0','{balance}','0','{balance}','0','0','0','0','NO_FLOW','0','COMPLETE','COMPLETE','2026-08-01T00:00:00Z');"
        ));
    }

    async fn treasury(&self, account_ids: Option<Vec<String>>) -> TreasuryReport {
        self.treasury
            .report(
                TreasuryRequest {
                    start_date: START.into(),
                    end_date: END.into(),
                    account_ids,
                },
                TIMEZONE,
                "EUR",
            )
            .await
            .unwrap()
    }

    async fn spending_outflow(
        &self,
        start: &str,
        end: &str,
        account_ids: Option<Vec<String>>,
    ) -> f64 {
        self.analytics
            .monthly_report(
                ReportRequest {
                    start_date: start.into(),
                    end_date: end.into(),
                    account_ids,
                    category_ids: None,
                },
                TIMEZONE,
                "EUR",
            )
            .await
            .unwrap()
            .current
            .outflow
    }
}

/// June: a salary paid just after midnight on the 1st in Paris (still May 31 in UTC), a
/// meal whose amount already includes its fee (the account loses the amount, as
/// Spending counts it), a trip in an excluded category, a refund, 500 set aside in
/// the brokerage account, 100 moved to the cash savings account. July: an unexplained
/// credit, 50 brought back from the brokerage account, an expense not posted yet, and a
/// statement balance 10 below what the activities explain.
async fn fixture() -> Fixture {
    let f = Fixture::new().await;
    f.activity(
        "salary",
        "checking",
        "DEPOSIT",
        None,
        "POSTED",
        "2026-05-31T22:30:00Z",
        "2000",
        "0",
        None,
        None,
    );
    f.activity(
        "meal",
        "checking",
        "WITHDRAWAL",
        None,
        "POSTED",
        "2026-06-03T12:00:00Z",
        "100",
        "2",
        None,
        Some("cat_food"),
    );
    f.activity(
        "trip",
        "checking",
        "WITHDRAWAL",
        None,
        "POSTED",
        "2026-06-04T12:00:00Z",
        "300",
        "0",
        None,
        Some("cat_travel"),
    );
    f.activity(
        "refund",
        "checking",
        "CREDIT",
        Some("REFUND"),
        "POSTED",
        "2026-06-05T12:00:00Z",
        "20",
        "0",
        None,
        None,
    );
    f.activity(
        "save-out",
        "checking",
        "TRANSFER_OUT",
        None,
        "POSTED",
        "2026-06-06T12:00:00Z",
        "500",
        "0",
        Some("save"),
        None,
    );
    f.activity(
        "save-in",
        "brokerage",
        "TRANSFER_IN",
        None,
        "POSTED",
        "2026-06-06T12:00:00Z",
        "500",
        "0",
        Some("save"),
        None,
    );
    f.activity(
        "move-out",
        "checking",
        "TRANSFER_OUT",
        None,
        "POSTED",
        "2026-06-07T12:00:00Z",
        "100",
        "0",
        Some("move"),
        None,
    );
    f.activity(
        "move-in",
        "cash-savings",
        "TRANSFER_IN",
        None,
        "POSTED",
        "2026-06-07T12:00:00Z",
        "100",
        "0",
        Some("move"),
        None,
    );
    f.activity(
        "credit",
        "checking",
        "CREDIT",
        None,
        "POSTED",
        "2026-07-02T12:00:00Z",
        "15",
        "0",
        None,
        None,
    );
    f.activity(
        "back-out",
        "brokerage",
        "TRANSFER_OUT",
        None,
        "POSTED",
        "2026-07-03T12:00:00Z",
        "50",
        "0",
        Some("back"),
        None,
    );
    f.activity(
        "back-in",
        "checking",
        "TRANSFER_IN",
        None,
        "POSTED",
        "2026-07-03T12:00:00Z",
        "50",
        "0",
        Some("back"),
        None,
    );
    f.activity(
        "later",
        "checking",
        "WITHDRAWAL",
        None,
        "PENDING",
        "2026-07-04T12:00:00Z",
        "40",
        "0",
        None,
        Some("cat_food"),
    );
    f.cash("checking", "2026-05-31", "1000");
    f.cash("checking", "2026-06-30", "2020");
    f.cash("checking", "2026-07-31", "2075");
    f.cash("cash-savings", "2026-06-30", "100");
    f
}

fn change(flows: &TreasuryFlows) -> f64 {
    flows.income - flows.spending - flows.excluded_spending - flows.saved
        + flows.from_savings
        + flows.internal_transfers
        + flows.other
        + flows.pending
        + flows.unexplained
}

#[tokio::test]
async fn each_month_explains_the_balance_change_with_the_spending_flows() {
    let f = fixture().await;
    let report = f.treasury(None).await;

    assert_eq!(report.account_ids, vec!["checking", "cash-savings"]);
    assert_eq!(
        (report.start_date.as_str(), report.end_date.as_str()),
        ("2026-06-01", "2026-07-31")
    );
    let months: Vec<&str> = report.months.iter().map(|m| m.month.as_str()).collect();
    assert_eq!(months, vec!["2026-06", "2026-07"]);

    let june = &report.months[0];
    assert_eq!(
        (june.opening_balance, june.closing_balance),
        (1000.0, 2120.0)
    );
    assert_eq!(
        june.flows,
        TreasuryFlows {
            income: 2000.0,
            spending: 80.0,
            excluded_spending: 300.0,
            saved: 500.0,
            ..TreasuryFlows::default()
        }
    );

    let july = &report.months[1];
    assert_eq!(
        (july.opening_balance, july.closing_balance),
        (2120.0, 2175.0)
    );
    assert_eq!(
        july.flows,
        TreasuryFlows {
            spending: 40.0,
            from_savings: 50.0,
            other: 15.0,
            pending: 40.0,
            unexplained: -10.0,
            ..TreasuryFlows::default()
        }
    );

    for month in &report.months {
        assert_eq!(
            month.closing_balance - month.opening_balance,
            change(&month.flows)
        );
    }
    assert_eq!(
        (report.opening_balance, report.closing_balance),
        (1000.0, 2175.0)
    );
    assert_eq!(report.flows.unexplained, -10.0);
    assert_eq!(
        report.closing_balance - report.opening_balance,
        change(&report.flows)
    );
}

#[tokio::test]
async fn spending_matches_the_spending_report_for_the_same_accounts_and_period() {
    let f = fixture().await;
    let report = f.treasury(None).await;
    assert_eq!(
        report.flows.spending,
        f.spending_outflow(START, END, None).await
    );
    assert_eq!(
        report.months[0].flows.spending,
        f.spending_outflow(START, "2026-06-30T21:59:59Z", None)
            .await
    );

    let checking = Some(vec!["checking".to_string()]);
    let narrowed = f.treasury(checking.clone()).await;
    assert_eq!(
        narrowed.flows.spending,
        f.spending_outflow(START, END, checking).await
    );
}

#[tokio::test]
async fn a_narrowed_selection_shows_the_moves_to_the_other_tracked_accounts() {
    let f = fixture().await;
    let report = f.treasury(Some(vec!["checking".into()])).await;
    assert_eq!(report.account_ids, vec!["checking"]);
    let june = &report.months[0];
    assert_eq!(
        (june.opening_balance, june.closing_balance),
        (1000.0, 2020.0)
    );
    assert_eq!(june.flows.internal_transfers, -100.0);
    assert_eq!(june.flows.unexplained, 0.0);
}

#[tokio::test]
async fn the_daily_balance_carries_each_account_forward() {
    let f = fixture().await;
    let report = f.treasury(None).await;
    assert_eq!(report.daily_balances.len(), 61);
    let on = |date: &str| {
        report
            .daily_balances
            .iter()
            .find(|day| day.date == date)
            .unwrap()
            .balance
    };
    assert_eq!(on("2026-06-01"), 1000.0);
    assert_eq!(on("2026-06-29"), 1000.0);
    assert_eq!(on("2026-06-30"), 2120.0);
    assert_eq!(on("2026-07-31"), 2175.0);
}

#[tokio::test]
async fn accounts_outside_the_spending_set_give_an_empty_report() {
    let f = fixture().await;
    let report = f.treasury(Some(vec!["brokerage".into()])).await;
    assert!(report.account_ids.is_empty());
    assert!(report.months.is_empty());
    assert!(report.daily_balances.is_empty());
}

#[tokio::test]
async fn the_reserve_divides_the_cash_by_the_average_monthly_spending() {
    let f = fixture().await;
    let reserve = f.treasury(None).await.reserve;
    // June and July are the only complete months of history: (80 + 40) / 2.
    assert_eq!(reserve.average_monthly_spending, 60.0);
    assert_eq!(
        (
            reserve.average_from.as_deref(),
            reserve.average_to.as_deref()
        ),
        (Some("2026-06"), Some("2026-07"))
    );
    assert_eq!(reserve.cash, 2175.0);
    assert_eq!(reserve.months_covered, Some(2175.0 / 60.0));
    let june = &reserve.history[0];
    assert_eq!(
        (june.month.as_str(), june.date.as_str()),
        ("2026-06", "2026-06-30")
    );
    assert_eq!((june.cash, june.average_monthly_spending), (2120.0, 80.0));
    assert_eq!(june.months_covered, Some(26.5));
    assert_eq!(reserve.history.len(), 2);
}

#[tokio::test]
async fn the_emergency_fund_divides_by_the_treasury_reserve_average_of_today() {
    use wealthfolio_core::goals::GoalSpendingSource;
    use wealthfolio_core::utils::time_utils::{parse_user_timezone_or_default, user_today};

    let f = fixture().await;
    let source = wealthfolio_spending::treasury::TreasuryGoalSpending::new(
        f.treasury.clone(),
        Arc::new(std::sync::RwLock::new(TIMEZONE.to_string())),
        Arc::new(std::sync::RwLock::new("EUR".to_string())),
    );
    let spending = source.monthly_spending().await.unwrap().unwrap();

    // The Treasury tab's months of reserve for any period ending today divide by it.
    let today = user_today(parse_user_timezone_or_default(TIMEZONE));
    let end = format!("{today}T12:00:00Z");
    let reserve = f
        .treasury
        .report(
            TreasuryRequest {
                start_date: START.into(),
                end_date: end,
                account_ids: None,
            },
            TIMEZONE,
            "EUR",
        )
        .await
        .unwrap()
        .reserve;
    assert_eq!(
        spending.average_monthly_spending,
        reserve.average_monthly_spending
    );
    assert_eq!(spending.average_from, reserve.average_from);
    assert_eq!(spending.average_to, reserve.average_to);
    assert_eq!(spending.currency, "EUR");
    // June and July's spending (80 + 40) over the complete months since June.
    let months =
        wealthfolio_core::goals::goal_insights::emergency_fund_target(1.0, Some(&spending))
            .unwrap();
    assert!(months > 0.0 && months <= 60.0, "average {months}");
}

#[tokio::test]
async fn transfers_between_own_accounts_are_listed_by_month() {
    let f = fixture().await;
    let report = f.treasury(None).await;
    let transfer = |month: &str, from: &str, to: &str, amount: f64| TreasuryTransfer {
        month: month.into(),
        from_account_id: from.into(),
        to_account_id: to.into(),
        amount,
        count: 1,
    };
    assert_eq!(
        report.transfers,
        vec![
            transfer("2026-06", "checking", "brokerage", 500.0),
            transfer("2026-06", "checking", "cash-savings", 100.0),
            transfer("2026-07", "brokerage", "checking", 50.0),
        ]
    );
    let reached: Vec<(&str, Option<LiquidityLevel>, bool)> = report
        .transfer_accounts
        .iter()
        .map(|a| (a.id.as_str(), a.level, a.retained))
        .collect();
    assert_eq!(
        reached,
        vec![
            ("brokerage", None, false),
            ("cash-savings", Some(LiquidityLevel::Savings), true),
            ("checking", Some(LiquidityLevel::Immediate), true),
        ]
    );
}

#[tokio::test]
async fn each_account_has_its_level_and_balances_and_the_user_can_set_the_level() {
    let f = fixture().await;
    let report = f.treasury(None).await;
    let levels: Vec<(&str, LiquidityLevel, bool)> = report
        .accounts
        .iter()
        .map(|a| (a.id.as_str(), a.level, a.level_is_set))
        .collect();
    assert_eq!(
        levels,
        vec![
            ("checking", LiquidityLevel::Immediate, false),
            ("cash-savings", LiquidityLevel::Savings, false),
        ]
    );
    // The accounts' balances add up to the total, day by day.
    for (i, day) in report.daily_balances.iter().enumerate() {
        let sum: f64 = report.accounts.iter().map(|a| a.balances[i]).sum();
        assert_eq!(sum, day.balance, "{}", day.date);
    }
    assert_eq!(report.accounts[1].closing_balance, 100.0);

    let settings = f
        .treasury
        .update_settings(TreasurySettingsUpdate {
            liquidity_levels: Some(
                [("cash-savings".to_string(), Some(LiquidityLevel::Locked))].into(),
            ),
            low_balance_threshold: Some(Some(250.0)),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(settings.low_balance_threshold, Some(250.0));
    let report = f.treasury(None).await;
    assert_eq!(report.accounts[1].level, LiquidityLevel::Locked);
    assert!(report.accounts[1].level_is_set);

    let settings = f
        .treasury
        .update_settings(TreasurySettingsUpdate {
            liquidity_levels: Some([("cash-savings".to_string(), None)].into()),
            low_balance_threshold: Some(None),
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(settings.liquidity_levels.is_empty());
    assert_eq!(settings.low_balance_threshold, None);
    assert_eq!(f.treasury.settings().await.unwrap(), settings);
}

#[tokio::test]
async fn the_forecast_starts_from_today_and_keeps_the_dismissed_recurrences() {
    let f = fixture().await;
    let report = f.treasury(None).await;
    let forecast = &report.forecast;
    assert_eq!(forecast.dates.len(), 91);
    assert_eq!(forecast.dates[0], forecast.start_date);
    // The fixture's history ended months ago: no rhythm is still running.
    assert!(forecast.recurrences.is_empty() && forecast.operations.is_empty());
    let starts: Vec<(&str, f64)> = forecast
        .accounts
        .iter()
        .map(|a| (a.account_id.as_str(), a.expected[0]))
        .collect();
    let closings: Vec<(&str, f64)> = report
        .accounts
        .iter()
        .map(|a| (a.id.as_str(), a.closing_balance))
        .collect();
    assert_eq!(starts, closings);

    // Dismissed one by one, from reports that may show other accounts or rhythms: each
    // choice adds to the others, and restoring one keeps the rest.
    let dismiss = |id: &str| TreasurySettingsUpdate {
        dismiss_recurrences: vec![id.to_string()],
        ..Default::default()
    };
    f.treasury.update_settings(dismiss("rent")).await.unwrap();
    f.treasury.update_settings(dismiss("gym")).await.unwrap();
    let settings = f
        .treasury
        .update_settings(TreasurySettingsUpdate {
            restore_recurrences: vec!["rent".to_string()],
            ..Default::default()
        })
        .await
        .unwrap();
    let gym: std::collections::BTreeSet<String> = ["gym".to_string()].into();
    assert_eq!(settings.dismissed_recurrences, gym);
    assert_eq!(
        f.treasury.settings().await.unwrap().dismissed_recurrences,
        gym
    );
}

#[tokio::test]
async fn simultaneous_settings_changes_all_land() {
    let f = fixture().await;
    let dismiss = |id: &str| {
        f.treasury.update_settings(TreasurySettingsUpdate {
            dismiss_recurrences: vec![id.to_string()],
            ..Default::default()
        })
    };
    let results = tokio::join!(
        dismiss("r0"),
        dismiss("r1"),
        dismiss("r2"),
        dismiss("r3"),
        dismiss("r4"),
        dismiss("r5")
    );
    for result in [
        results.0, results.1, results.2, results.3, results.4, results.5,
    ] {
        result.unwrap();
    }
    let dismissed = f.treasury.settings().await.unwrap().dismissed_recurrences;
    let ids: std::collections::BTreeSet<String> = (0..6).map(|i| format!("r{i}")).collect();
    assert_eq!(dismissed, ids);
}

#[tokio::test]
async fn the_forecast_reads_today_s_rates_whatever_the_period() {
    let f = fixture().await;
    // The savings account in dollars: worth half a euro at the period's end, two today.
    f.seed(&format!(
        "UPDATE accounts SET currency = 'USD' WHERE id = 'cash-savings';
         INSERT INTO assets (id, kind, instrument_symbol, quote_ccy, quote_mode)
           VALUES ('fx-usd-eur', 'FX', 'USD', 'EUR', 'MANUAL');
         INSERT INTO quotes (id, asset_id, day, close, source, currency, timestamp, created_at) VALUES
           ('then', 'fx-usd-eur', '2026-07-31', '0.5', 'MANUAL', 'EUR', '2026-07-31T12:00:00Z', datetime('now')),
           ('now', 'fx-usd-eur', '{today}', '2', 'MANUAL', 'EUR', '{today}T12:00:00Z', datetime('now'));",
        today = chrono::Utc::now().date_naive()
    ));
    f.fx.initialize().unwrap();
    let report = f.treasury(None).await;
    let savings = report
        .accounts
        .iter()
        .find(|a| a.id == "cash-savings")
        .unwrap();
    assert_eq!(savings.closing_balance, 50.0);
    let forecast = report
        .forecast
        .accounts
        .iter()
        .find(|a| a.account_id == "cash-savings")
        .unwrap();
    assert_eq!(forecast.expected[0], 200.0);
}

#[tokio::test]
async fn interest_fees_and_taxes_are_summed_by_year_and_account() {
    let f = fixture().await;
    f.activity(
        "interest",
        "cash-savings",
        "INTEREST",
        None,
        "POSTED",
        "2026-07-15T12:00:00Z",
        "3",
        "0",
        None,
        None,
    );
    f.activity(
        "bank-fee",
        "checking",
        "FEE",
        None,
        "POSTED",
        "2026-08-10T12:00:00Z",
        "4",
        "0",
        None,
        None,
    );
    let charges = f.treasury(None).await.charges;
    let of = |account: &str| charges.iter().find(|c| c.account_id == account).unwrap();
    // The meal's fee field counts too: 2 included in its amount, plus the standalone 4.
    assert_eq!((of("checking").year, of("checking").fees), (2026, 6.0));
    assert_eq!(of("checking").interest, 0.0);
    let savings = of("cash-savings");
    // 3 over an average balance of 100.
    assert_eq!(
        (savings.interest, savings.effective_rate),
        (3.0, Some(0.03))
    );
    assert_eq!(charges.len(), 2);
}

#[tokio::test]
async fn a_missing_rate_is_noted_only_for_the_period() {
    let f = fixture().await;
    // A fee in francs without a rate, in the period's year but after the period.
    f.activity(
        "later-fee",
        "checking",
        "FEE",
        None,
        "POSTED",
        "2026-08-10T12:00:00Z",
        "4",
        "0",
        None,
        None,
    );
    f.seed("UPDATE activities SET currency = 'CHF' WHERE id = 'later-fee';");
    let report = f.treasury(None).await;
    assert_eq!(report.calculation_quality.missing_fx_transactions, 0);
}

/// The debt ratio and the profile read the light report: its months and reserve must be the
/// full report's, and its counted income the months' income without the categories left out.
#[tokio::test]
async fn the_light_report_matches_the_full_one_and_counts_the_income_chosen() {
    let f = fixture().await;
    // Health refunds paid into the current account in July, as income.
    f.activity(
        "health",
        "checking",
        "DEPOSIT",
        None,
        "POSTED",
        "2026-07-10T12:00:00Z",
        "70",
        "0",
        None,
        None,
    );
    f.seed(
        "INSERT INTO activity_taxonomy_assignments (id,activity_id,taxonomy_id,category_id,weight,source,created_at,updated_at)
         VALUES ('asg-health','health','income_sources','cat_income_reimbursements',10000,'manual',CURRENT_TIMESTAMP,CURRENT_TIMESTAMP);",
    );
    let full = f.treasury(None).await;
    let today = chrono::NaiveDate::from_ymd_opt(2026, 7, 31).unwrap();
    let light = f
        .treasury
        .income_and_reserve(today, TIMEZONE, "EUR")
        .await
        .unwrap();
    let keys: Vec<&str> = light.months.iter().map(|m| m.month.as_str()).collect();
    assert_eq!(keys.len(), 13);
    assert_eq!((keys[0], keys[12]), ("2025-07", "2026-07"));
    for month in &full.months {
        let same = light
            .months
            .iter()
            .find(|m| m.month == month.month)
            .unwrap();
        assert_eq!(same.income, month.flows.income, "{}", month.month);
        assert_eq!(same.counted_income, same.income, "{}", month.month);
    }
    let mut reserve = full.reserve.clone();
    reserve.history.clear();
    assert_eq!(light.reserve, reserve);
    let names: Vec<&str> = light.accounts.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["Checking", "Cash savings"]);

    // "Other income" left out, with its reimbursements: July counts the salary-free rest
    // without the 70; June's salary has no category and still counts.
    f.treasury
        .update_settings(TreasurySettingsUpdate {
            debt_ratio_excluded_income: Some(["cat_income_other".to_string()].into()),
            ..TreasurySettingsUpdate::default()
        })
        .await
        .unwrap();
    let light = f
        .treasury
        .income_and_reserve(today, TIMEZONE, "EUR")
        .await
        .unwrap();
    let month = |key: &str| {
        light
            .months
            .iter()
            .find(|m| m.month == key)
            .unwrap()
            .clone()
    };
    assert_eq!(
        month("2026-07").income - month("2026-07").counted_income,
        70.0
    );
    assert_eq!(month("2026-06").counted_income, 2000.0);
    assert_eq!(light.excluded_income, ["cat_income_other"]);

    // The income with no category left out as well: June's salary goes.
    f.treasury
        .update_settings(TreasurySettingsUpdate {
            debt_ratio_excluded_income: Some(
                [
                    "cat_income_other".to_string(),
                    "__uncategorized__".to_string(),
                ]
                .into(),
            ),
            ..TreasurySettingsUpdate::default()
        })
        .await
        .unwrap();
    let light = f
        .treasury
        .income_and_reserve(today, TIMEZONE, "EUR")
        .await
        .unwrap();
    let june = light.months.iter().find(|m| m.month == "2026-06").unwrap();
    assert_eq!((june.income, june.counted_income), (2000.0, 0.0));
}
