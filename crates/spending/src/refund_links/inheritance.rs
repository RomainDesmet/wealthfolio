//! What a linked refund takes from the purchases it pays back.

use rust_decimal::Decimal;

/// A purchase as its refund sees it: its absolute amount, its spending
/// allocations (its split lines, or its single category for the whole
/// amount; empty when uncategorized) and its event.
#[derive(Debug, Clone, PartialEq)]
pub struct PurchaseShare {
    pub amount: Decimal,
    pub allocations: Vec<(String, Decimal)>,
    pub event_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum InheritedCategory {
    /// The purchases are uncategorized: so is the refund.
    None,
    /// Every purchase sits in this one category.
    Single(String),
    /// Split lines for the refund, in the purchases' categories, adding up
    /// to the refund's amount.
    Splits(Vec<(String, Decimal)>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Inheritance {
    pub category: InheritedCategory,
    pub event_id: Option<String>,
}

/// What a refund of `refund_amount` takes from its purchases.
///
/// Category: the purchases' categories weighted by what was spent in each.
/// One category is taken whole; several split the refund in proportion, so a
/// refund of a groceries-and-household receipt nets against both the way the
/// receipt counted. Uncategorized parts of the purchases carry no weight (a
/// split line needs a category); only when nothing is categorized does the
/// refund stay uncategorized.
///
/// Event: a refund has one event at most, so it takes the event under which
/// most of the purchases' money was spent — no event when that is the larger
/// part. Ties go to the earlier purchase.
pub fn inherit(refund_amount: Decimal, purchases: &[PurchaseShare]) -> Inheritance {
    let mut weights: Vec<(String, Decimal)> = Vec::new();
    for purchase in purchases {
        for (category_id, amount) in &purchase.allocations {
            if *amount <= Decimal::ZERO {
                continue;
            }
            match weights.iter_mut().find(|(id, _)| id == category_id) {
                Some((_, total)) => *total += *amount,
                None => weights.push((category_id.clone(), *amount)),
            }
        }
    }
    let category = match weights.len() {
        0 => InheritedCategory::None,
        1 => InheritedCategory::Single(weights.remove(0).0),
        _ => {
            let mut splits = allocate_proportionally(refund_amount, &weights);
            match splits.len() {
                0 => InheritedCategory::None,
                1 => InheritedCategory::Single(splits.remove(0).0),
                _ => InheritedCategory::Splits(splits),
            }
        }
    };

    let mut events: Vec<(Option<String>, Decimal)> = Vec::new();
    for purchase in purchases {
        match events.iter_mut().find(|(id, _)| *id == purchase.event_id) {
            Some((_, total)) => *total += purchase.amount,
            None => events.push((purchase.event_id.clone(), purchase.amount)),
        }
    }
    let mut event_id = None;
    let mut best = Decimal::MIN;
    for (id, total) in events {
        if total > best {
            best = total;
            event_id = id;
        }
    }

    Inheritance { category, event_id }
}

/// Shares `total` across `weights` in proportion, in cents, so the shares add
/// up to `total` exactly: the rounding remainder goes to the largest weight.
/// Shares that round to nothing are left out; order follows `weights`.
pub fn allocate_proportionally<K: Clone>(
    total: Decimal,
    weights: &[(K, Decimal)],
) -> Vec<(K, Decimal)> {
    let weight_sum: Decimal = weights
        .iter()
        .map(|(_, weight)| *weight)
        .filter(|weight| *weight > Decimal::ZERO)
        .sum();
    if total <= Decimal::ZERO || weight_sum <= Decimal::ZERO {
        return Vec::new();
    }
    let mut shares: Vec<(K, Decimal)> = weights
        .iter()
        .filter(|(_, weight)| *weight > Decimal::ZERO)
        .map(|(key, weight)| (key.clone(), (total * *weight / weight_sum).round_dp(2)))
        .collect();
    let remainder = total - shares.iter().map(|(_, share)| *share).sum::<Decimal>();
    if remainder != Decimal::ZERO {
        // The largest weight absorbs the cent or two of rounding.
        let largest = weights
            .iter()
            .filter(|(_, weight)| *weight > Decimal::ZERO)
            .enumerate()
            .fold((0, Decimal::MIN), |best, (index, (_, weight))| {
                if *weight > best.1 {
                    (index, *weight)
                } else {
                    best
                }
            })
            .0;
        shares[largest].1 += remainder;
    }
    shares.retain(|(_, share)| *share > Decimal::ZERO);
    shares
}

#[cfg(test)]
mod tests {
    use super::*;
    fn dec(value: &str) -> Decimal {
        value.parse().expect("decimal")
    }

    fn purchase(
        amount: Decimal,
        allocations: &[(&str, Decimal)],
        event: Option<&str>,
    ) -> PurchaseShare {
        PurchaseShare {
            amount,
            allocations: allocations
                .iter()
                .map(|(id, amount)| (id.to_string(), *amount))
                .collect(),
            event_id: event.map(str::to_string),
        }
    }

    #[test]
    fn one_purchase_gives_its_category_and_event() {
        let inherited = inherit(
            dec("56"),
            &[purchase(dec("80"), &[("health", dec("80"))], Some("trip"))],
        );
        assert_eq!(
            inherited.category,
            InheritedCategory::Single("health".into())
        );
        assert_eq!(inherited.event_id.as_deref(), Some("trip"));
    }

    #[test]
    fn purchases_sharing_a_category_keep_it_whole() {
        let inherited = inherit(
            dec("30"),
            &[
                purchase(dec("20"), &[("groceries", dec("20"))], None),
                purchase(dec("40"), &[("groceries", dec("40"))], None),
            ],
        );
        assert_eq!(
            inherited.category,
            InheritedCategory::Single("groceries".into())
        );
        assert_eq!(inherited.event_id, None);
    }

    #[test]
    fn several_categories_split_the_refund_in_proportion_to_the_amounts() {
        let inherited = inherit(
            dec("50"),
            &[
                purchase(
                    dec("60"),
                    &[("groceries", dec("45")), ("household", dec("15"))],
                    None,
                ),
                purchase(dec("40"), &[("household", dec("40"))], None),
            ],
        );
        // groceries 45 / household 55 of 100 spent.
        assert_eq!(
            inherited.category,
            InheritedCategory::Splits(vec![
                ("groceries".into(), dec("22.50")),
                ("household".into(), dec("27.50")),
            ])
        );
    }

    #[test]
    fn rounding_lands_on_the_largest_share_and_adds_up() {
        let shares = allocate_proportionally(
            dec("10"),
            &[("a", dec("1")), ("b", dec("1")), ("c", dec("1"))],
        );
        assert_eq!(shares.iter().map(|(_, s)| *s).sum::<Decimal>(), dec("10"));
        assert_eq!(shares[0], ("a", dec("3.34")));
        assert_eq!(shares[1], ("b", dec("3.33")));
    }

    #[test]
    fn uncategorized_purchases_leave_the_refund_uncategorized() {
        let inherited = inherit(dec("5"), &[purchase(dec("10"), &[], Some("party"))]);
        assert_eq!(inherited.category, InheritedCategory::None);
        assert_eq!(inherited.event_id.as_deref(), Some("party"));
    }

    #[test]
    fn uncategorized_parts_carry_no_weight() {
        let inherited = inherit(
            dec("12"),
            &[
                purchase(dec("30"), &[], None),
                purchase(dec("10"), &[("books", dec("10"))], None),
            ],
        );
        assert_eq!(
            inherited.category,
            InheritedCategory::Single("books".into())
        );
    }

    #[test]
    fn the_event_of_most_of_the_money_wins() {
        let inherited = inherit(
            dec("10"),
            &[
                purchase(dec("30"), &[], Some("trip")),
                purchase(dec("50"), &[], None),
                purchase(dec("40"), &[], Some("trip")),
            ],
        );
        assert_eq!(inherited.event_id.as_deref(), Some("trip"));
        let inherited = inherit(
            dec("10"),
            &[
                purchase(dec("30"), &[], Some("trip")),
                purchase(dec("50"), &[], None),
            ],
        );
        assert_eq!(inherited.event_id, None);
    }

    #[test]
    fn nothing_to_share_gives_nothing() {
        assert!(allocate_proportionally(dec("10"), &[("a", Decimal::ZERO)]).is_empty());
        assert!(allocate_proportionally(Decimal::ZERO, &[("a", dec("1"))]).is_empty());
    }
}
