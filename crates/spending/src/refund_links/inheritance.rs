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
    /// The purchases have no category to give for the whole refund: one of
    /// them at least is uncategorized. The refund keeps the category (or the
    /// split lines) it has, its own or the last it took.
    Keep,
    /// Every purchase sits in this one category.
    Single(String),
    /// Split lines for the refund, in the purchases' categories, adding up
    /// to the refund's amount.
    Splits(Vec<(String, Decimal)>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum InheritedEvent {
    /// None of the purchases has an event: the refund keeps its own.
    Keep,
    /// The event under which most of the purchases' money was spent; `None`
    /// when most of it was spent under no event.
    Set(Option<String>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Inheritance {
    pub category: InheritedCategory,
    pub event: InheritedEvent,
}

/// What a refund of `refund_amount` takes from its purchases.
///
/// Category: the purchases' categories weighted by what was paid in each,
/// the way the lists net a refund against its purchases. One category is
/// taken whole; several split the refund in proportion, so a refund of a
/// groceries-and-household receipt nets against both the way the receipt
/// counted. The share of an uncategorized purchase would stay uncategorized,
/// and a refund cannot be partly uncategorized (split lines cover the whole
/// amount): while one of its purchases is uncategorized, the refund keeps the
/// category it has rather than giving that share to the others' categories.
///
/// Event: a refund has one event at most, so it takes the event under which
/// most of the purchases' money was spent — no event when that is the larger
/// part. Ties go to the earlier purchase. When none of the purchases has an
/// event, the refund keeps its own.
pub fn inherit(refund_amount: Decimal, purchases: &[PurchaseShare]) -> Inheritance {
    Inheritance {
        category: inherit_category(refund_amount, purchases),
        event: inherit_event(purchases),
    }
}

fn inherit_category(refund_amount: Decimal, purchases: &[PurchaseShare]) -> InheritedCategory {
    let uncategorized = purchases.iter().any(|purchase| {
        purchase.amount > Decimal::ZERO
            && !purchase
                .allocations
                .iter()
                .any(|(_, amount)| *amount > Decimal::ZERO)
    });
    if uncategorized {
        return InheritedCategory::Keep;
    }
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
    match weights.len() {
        0 => InheritedCategory::Keep,
        1 => InheritedCategory::Single(weights.remove(0).0),
        _ => {
            let mut splits = allocate_proportionally(refund_amount, &weights);
            match splits.len() {
                0 => InheritedCategory::Keep,
                1 => InheritedCategory::Single(splits.remove(0).0),
                _ => InheritedCategory::Splits(splits),
            }
        }
    }
}

fn inherit_event(purchases: &[PurchaseShare]) -> InheritedEvent {
    if purchases.iter().all(|purchase| purchase.event_id.is_none()) {
        return InheritedEvent::Keep;
    }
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
    InheritedEvent::Set(event_id)
}

/// Shares `total` across `weights` in proportion, in cents, so the shares add
/// up to `total` exactly: each share is first cut down to the cent, then the
/// cents left over go one each to the shares that lost the most in the cut
/// (the earlier one on a tie); a fraction of a cent in `total` goes with the
/// first of them. Shares of nothing are left out; order follows `weights`.
pub fn allocate_proportionally<K: Clone>(
    total: Decimal,
    weights: &[(K, Decimal)],
) -> Vec<(K, Decimal)> {
    let weights: Vec<&(K, Decimal)> = weights
        .iter()
        .filter(|(_, weight)| *weight > Decimal::ZERO)
        .collect();
    let weight_sum: Decimal = weights.iter().map(|(_, weight)| *weight).sum();
    if total <= Decimal::ZERO || weight_sum <= Decimal::ZERO {
        return Vec::new();
    }
    // Whole cents, so the cut and what is left of it are exact; a total
    // finer than the cent keeps its fraction aside.
    let hundred = Decimal::ONE_HUNDRED;
    let total_cents = (total * hundred).trunc();
    let fraction = total - total_cents / hundred;
    let mut shares: Vec<(K, Decimal)> = Vec::with_capacity(weights.len());
    let mut cut: Vec<(usize, Decimal)> = Vec::with_capacity(weights.len());
    for (index, (key, weight)) in weights.iter().enumerate() {
        let exact = total_cents * *weight / weight_sum;
        let floored = exact.trunc();
        shares.push((key.clone(), floored));
        cut.push((index, exact - floored));
    }
    // Largest cut first; the sort is stable, so ties keep the weights' order.
    cut.sort_by_key(|&(_, rest)| std::cmp::Reverse(rest));
    let mut left = total_cents - shares.iter().map(|(_, share)| *share).sum::<Decimal>();
    for (index, _) in &cut {
        if left < Decimal::ONE {
            break;
        }
        shares[*index].1 += Decimal::ONE;
        left -= Decimal::ONE;
    }
    for (_, share) in shares.iter_mut() {
        *share /= hundred;
    }
    if fraction > Decimal::ZERO {
        shares[cut[0].0].1 += fraction;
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
        assert_eq!(inherited.event, InheritedEvent::Set(Some("trip".into())));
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
        // Neither purchase has an event: the refund keeps its own.
        assert_eq!(inherited.event, InheritedEvent::Keep);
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
    fn uncategorized_purchases_leave_the_refund_its_own_category() {
        let inherited = inherit(dec("5"), &[purchase(dec("10"), &[], Some("party"))]);
        assert_eq!(inherited.category, InheritedCategory::Keep);
        assert_eq!(inherited.event, InheritedEvent::Set(Some("party".into())));
    }

    #[test]
    fn an_uncategorized_purchase_keeps_its_share_out_of_the_others_categories() {
        // 30 uncategorized and 10 in books, refund 12: books would get 3 and
        // the uncategorized purchase 9, which no split line can hold. Giving
        // books all 12 (books net -2) is what this replaces.
        let inherited = inherit(
            dec("12"),
            &[
                purchase(dec("30"), &[], None),
                purchase(dec("10"), &[("books", dec("10"))], None),
            ],
        );
        assert_eq!(inherited.category, InheritedCategory::Keep);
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
        assert_eq!(inherited.event, InheritedEvent::Set(Some("trip".into())));
        let inherited = inherit(
            dec("10"),
            &[
                purchase(dec("30"), &[], Some("trip")),
                purchase(dec("50"), &[], None),
            ],
        );
        assert_eq!(inherited.event, InheritedEvent::Set(None));
    }

    #[test]
    fn small_amounts_share_out_exactly() {
        // Each share rounded to the nearest cent gave 0.01 five times over
        // for a total of 0.03.
        let shares = allocate_proportionally(dec("0.03"), &[("a", dec("1")); 5]);
        assert_eq!(shares.iter().map(|(_, s)| *s).sum::<Decimal>(), dec("0.03"));
        assert_eq!(
            shares,
            vec![("a", dec("0.01")), ("a", dec("0.01")), ("a", dec("0.01"))]
        );
        // The cents left after the cut go to the largest remainders.
        let shares = allocate_proportionally(dec("1"), &[("a", dec("1")), ("b", dec("2"))]);
        assert_eq!(shares, vec![("a", dec("0.33")), ("b", dec("0.67"))]);
        // A fraction of a cent stays in the total.
        let shares = allocate_proportionally(dec("1.005"), &[("a", dec("1")), ("b", dec("1"))]);
        assert_eq!(
            shares.iter().map(|(_, s)| *s).sum::<Decimal>(),
            dec("1.005")
        );
    }

    #[test]
    fn nothing_to_share_gives_nothing() {
        assert!(allocate_proportionally(dec("10"), &[("a", Decimal::ZERO)]).is_empty());
        assert!(allocate_proportionally(Decimal::ZERO, &[("a", dec("1"))]).is_empty());
    }
}
