use std::sync::Arc;

use jiff::civil::Date;

use crate::domains::accounts::services::AccountService;
use crate::domains::dashboard::repositories::DashboardRepository;
use crate::domains::dashboard::{Bucket, Dashboard, NetWorth};
use crate::domains::ledger::repositories::LedgerRepository;
use crate::domains::taxonomy::services::TaxonomyService;
use crate::shared::dates::{DateRange, day_before};
use crate::shared::errors::DomainResult;
use crate::shared::types::UserId;

#[derive(Clone)]
pub struct DashboardService {
    dashboard: Arc<dyn DashboardRepository>,
    ledger: Arc<dyn LedgerRepository>,
    accounts: AccountService,
    taxonomy: TaxonomyService,
}

impl DashboardService {
    pub fn new(
        dashboard: Arc<dyn DashboardRepository>,
        ledger: Arc<dyn LedgerRepository>,
        accounts: AccountService,
        taxonomy: TaxonomyService,
    ) -> Self {
        Self {
            dashboard,
            ledger,
            accounts,
            taxonomy,
        }
    }

    /// Without a range, everything from the first transaction. The net worth and the series then
    /// end today; the totals also hold later transactions.
    pub async fn get(
        &self,
        user: UserId,
        range: Option<DateRange>,
        today: Date,
    ) -> DomainResult<Dashboard> {
        let shown = match range {
            Some(range) => range,
            None => {
                let first = self.ledger.first_date(user, None).await?;
                DateRange {
                    from: first.unwrap_or(today).min(today),
                    to: today,
                }
            }
        };
        let bucket = Bucket::for_range(shown);
        let accounts = self.accounts.directory(user).await?;
        let taxonomy = self.taxonomy.directory(user).await?;
        let groups = self.dashboard.groups(user, range, bucket).await?;
        let opening = self.ledger.balances(user, day_before(shown.from)).await?;
        let closing = self.ledger.balances(user, shown.to).await?;
        let net_worth = NetWorth::new(&accounts, &opening, &closing);
        Ok(Dashboard::new(
            shown, bucket, &groups, &accounts, &taxonomy, net_worth,
        ))
    }
}
