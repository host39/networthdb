use axum::Json;
use axum::extract::State;
use jiff::civil::Date;
use networthdb_contracts::{
    AccountAmount, Bucket, Cashflow, Dashboard, DetailsResponse, ErrorResponse, NamedAmount,
    NetWorth, SeriesPoint, TypeAmount,
};
use networthdb_core::domains::dashboard;
use networthdb_core::shared::dates::DateRange;
use networthdb_middleware::{Caller, HttpError, QueryParams};
use serde::Deserialize;
use utoipa::IntoParams;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::accounts::contract_type;
use crate::details;
use crate::state::Books;

pub fn router() -> OpenApiRouter<Books> {
    OpenApiRouter::new().routes(routes!(get_dashboard))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct DashboardQuery {
    /// With `to`; without both, everything until today.
    from: Option<Date>,
    to: Option<Date>,
    today: Option<Date>,
}

#[utoipa::path(
    get,
    path = "/dashboard",
    tag = "dashboard",
    security(("bearerAuth" = [])),
    params(DashboardQuery),
    responses(
        (status = OK, description = "Cashflow and net worth of the range", body = DetailsResponse<Dashboard>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn get_dashboard(
    State(state): State<Books>,
    Caller(user): Caller,
    QueryParams(query): QueryParams<DashboardQuery>,
) -> Result<Json<DetailsResponse<Dashboard>>, HttpError> {
    let range = DateRange::optional(query.from, query.to)?;
    let report = state
        .services
        .dashboard
        .get(user, range, state.today(query.today))
        .await?;
    Ok(details(contract(report)))
}

fn contract(report: dashboard::Dashboard) -> Dashboard {
    let cashflow = report.cashflow;
    let net_worth = report.net_worth;
    Dashboard {
        from: report.range.from,
        to: report.range.to,
        bucket: match report.bucket {
            dashboard::Bucket::Day => Bucket::Day,
            dashboard::Bucket::Week => Bucket::Week,
            dashboard::Bucket::Month => Bucket::Month,
        },
        cashflow: Cashflow {
            income: cashflow.income,
            spend: cashflow.spend,
            net: cashflow.net,
            transfer: cashflow.transfer,
            income_count: cashflow.income_count,
            spend_count: cashflow.spend_count,
            transfer_count: cashflow.transfer_count,
            uncategorized_spend: cashflow.uncategorized_spend,
            uncategorized_spend_count: cashflow.uncategorized_spend_count,
            unknown_counterpart: cashflow.unknown_counterpart,
            unknown_counterpart_count: cashflow.unknown_counterpart_count,
        },
        spend_by_category: named(report.spend_by_category),
        spend_by_subcategory: named(report.spend_by_subcategory),
        spend_by_account: report
            .spend_by_account
            .into_iter()
            .map(|item| AccountAmount {
                account_id: item.account_id,
                label: item.label,
                account_type: contract_type(item.account_type),
                amount: item.amount,
                transaction_count: item.count,
            })
            .collect(),
        income_by_category: named(report.income_by_category),
        series: report
            .series
            .into_iter()
            .map(|point| SeriesPoint {
                bucket_start: point.bucket_start,
                income: point.income,
                spend: point.spend,
            })
            .collect(),
        net_worth: NetWorth {
            opening: net_worth.opening,
            closing: net_worth.closing,
            change: net_worth.change,
            by_type: net_worth
                .by_type
                .into_iter()
                .map(|item| TypeAmount {
                    account_type: contract_type(item.account_type),
                    amount: item.amount,
                })
                .collect(),
        },
    }
}

fn named(items: Vec<dashboard::NamedAmount>) -> Vec<NamedAmount> {
    items
        .into_iter()
        .map(|item| NamedAmount {
            id: item.id,
            name: item.name,
            parent_id: item.parent_id,
            amount: item.amount,
            transaction_count: item.count,
        })
        .collect()
}
