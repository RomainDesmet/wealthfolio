//! The income the debt ratio divides by: the Spending report's income without the income
//! categories the user leaves out of it (a loan paid out, health refunds, a turnover…).
use std::collections::{BTreeSet, HashMap};

use rust_decimal::Decimal;
use wealthfolio_core::taxonomies::Category;

use crate::activity_allocations::{
    allocations_for_taxonomy, AssignmentsByActivity, SplitsByActivity,
};
use crate::category_exclusions::{ExclusionIndex, UNCATEGORIZED_SELECTION_ID};

pub(crate) const INCOME_TAXONOMY: &str = "income_sources";

/// The income categories left out, with their subcategories.
#[derive(Debug, Default)]
pub(crate) struct IncomeExclusions {
    categories: ExclusionIndex,
    uncategorized: bool,
    any: bool,
}

impl IncomeExclusions {
    /// `excluded`: category ids (a parent leaves out its children), and
    /// `UNCATEGORIZED_SELECTION_ID` for the income with no category.
    pub(crate) fn new(excluded: &BTreeSet<String>, meta: &HashMap<String, Category>) -> Self {
        let ids: Vec<String> = excluded
            .iter()
            .filter(|id| id.as_str() != UNCATEGORIZED_SELECTION_ID)
            .cloned()
            .collect();
        Self {
            categories: ExclusionIndex::new(&ids, meta),
            uncategorized: excluded.contains(UNCATEGORIZED_SELECTION_ID),
            any: !excluded.is_empty(),
        }
    }

    /// The part of an activity's income (in its own currency) that falls in a category left
    /// out: split lines first, else the activity's category, as the Spending report reads them.
    pub(crate) fn excluded_native(
        &self,
        activity_id: &str,
        income: Decimal,
        assignments: &AssignmentsByActivity,
        splits: &SplitsByActivity,
    ) -> Decimal {
        if !self.any || income.is_zero() {
            return Decimal::ZERO;
        }
        let allocations =
            allocations_for_taxonomy(activity_id, INCOME_TAXONOMY, income, assignments, splits);
        if allocations.is_empty() {
            return if self.uncategorized {
                income
            } else {
                Decimal::ZERO
            };
        }
        allocations
            .iter()
            .filter(|allocation| self.categories.is_excluded(&allocation.category_id))
            .map(|allocation| allocation.amount)
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDateTime;

    use super::*;
    use crate::activity_allocations::{group_assignments, group_splits};
    use crate::activity_assignments::ActivityTaxonomyAssignment;
    use crate::activity_splits::ActivitySplit;

    fn at() -> NaiveDateTime {
        chrono::NaiveDate::from_ymd_opt(2026, 1, 1)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap()
    }

    fn category(id: &str, parent: Option<&str>) -> Category {
        Category {
            id: id.to_string(),
            taxonomy_id: INCOME_TAXONOMY.to_string(),
            parent_id: parent.map(str::to_string),
            name: id.to_string(),
            key: id.to_string(),
            color: String::new(),
            description: None,
            sort_order: 0,
            created_at: at(),
            updated_at: at(),
            icon: None,
        }
    }

    fn meta() -> HashMap<String, Category> {
        [
            category("employment", None),
            category("salary", Some("employment")),
            category("other", None),
            category("refunds", Some("other")),
        ]
        .into_iter()
        .map(|c| (c.id.clone(), c))
        .collect()
    }

    fn assigned(activity: &str, category_id: &str) -> AssignmentsByActivity {
        group_assignments(vec![ActivityTaxonomyAssignment {
            id: format!("asg-{activity}"),
            activity_id: activity.to_string(),
            taxonomy_id: INCOME_TAXONOMY.to_string(),
            category_id: category_id.to_string(),
            weight: 10_000,
            source: "manual".to_string(),
            created_at: at(),
            updated_at: at(),
        }])
    }

    fn excluded(ids: &[&str]) -> IncomeExclusions {
        IncomeExclusions::new(&ids.iter().map(|id| id.to_string()).collect(), &meta())
    }

    #[test]
    fn nothing_left_out_counts_every_income() {
        let none = excluded(&[]);
        let refund = assigned("a", "refunds");
        assert_eq!(
            none.excluded_native("a", Decimal::from(80), &refund, &HashMap::new()),
            Decimal::ZERO
        );
    }

    #[test]
    fn a_parent_left_out_takes_its_subcategories_and_keeps_the_others() {
        let other = excluded(&["other"]);
        let refund = assigned("a", "refunds");
        let salary = assigned("b", "salary");
        assert_eq!(
            other.excluded_native("a", Decimal::from(80), &refund, &HashMap::new()),
            Decimal::from(80)
        );
        assert_eq!(
            other.excluded_native("b", Decimal::from(2_500), &salary, &HashMap::new()),
            Decimal::ZERO
        );
    }

    #[test]
    fn income_with_no_category_is_left_out_only_when_asked() {
        let loan_paid_out = Decimal::from(15_000);
        assert_eq!(
            excluded(&["other"]).excluded_native(
                "a",
                loan_paid_out,
                &HashMap::new(),
                &HashMap::new()
            ),
            Decimal::ZERO
        );
        assert_eq!(
            excluded(&[UNCATEGORIZED_SELECTION_ID]).excluded_native(
                "a",
                loan_paid_out,
                &HashMap::new(),
                &HashMap::new()
            ),
            loan_paid_out
        );
    }

    #[test]
    fn a_split_income_leaves_out_only_its_excluded_lines() {
        let line = |id: &str, category_id: &str, amount: i64| ActivitySplit {
            id: id.to_string(),
            activity_id: "a".to_string(),
            taxonomy_id: INCOME_TAXONOMY.to_string(),
            category_id: category_id.to_string(),
            amount: Decimal::from(amount),
            note: None,
            sort_order: 0,
            created_at: at(),
            updated_at: at(),
        };
        let splits = group_splits(vec![
            line("s1", "salary", 2_000),
            line("s2", "refunds", 300),
        ]);
        assert_eq!(
            excluded(&["refunds"]).excluded_native(
                "a",
                Decimal::from(2_300),
                &HashMap::new(),
                &splits
            ),
            Decimal::from(300)
        );
    }
}
