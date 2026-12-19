//! How readily an account's cash can be spent, deduced from the account when the user has
//! not said.

use wealthfolio_core::accounts::account_types;

use super::model::LiquidityLevel;

/// Words that mark savings locked until a term or an event.
const LOCKED: &[&str] = &[
    "pel", "cat", "terme", "bloque", "bloquee", "locked", "term", "cd",
];
/// Words that mark savings withdrawable at any time.
const SAVINGS: &[&str] = &[
    "livret", "lep", "ldd", "ldds", "cel", "epargne", "savings", "saving", "isa", "jeune",
];

/// The level of a cash or card account: a card is owed money; otherwise the account's group,
/// then its name, may say it holds savings ("Livret A", "PEL"); anything else is a current
/// account. `None` for accounts that do not hold spendable cash.
pub fn deduce_level(account_type: &str, group: Option<&str>, name: &str) -> Option<LiquidityLevel> {
    match account_type {
        account_types::CREDIT_CARD => Some(LiquidityLevel::Card),
        account_types::CASH => Some(
            group
                .and_then(level_from_words)
                .or_else(|| level_from_words(name))
                .unwrap_or(LiquidityLevel::Immediate),
        ),
        _ => None,
    }
}

fn level_from_words(text: &str) -> Option<LiquidityLevel> {
    let words = words(text);
    if words.iter().any(|w| LOCKED.contains(&w.as_str())) {
        Some(LiquidityLevel::Locked)
    } else if words.iter().any(|w| SAVINGS.contains(&w.as_str())) {
        Some(LiquidityLevel::Savings)
    } else {
        None
    }
}

/// Lower-case words without accents, so "Épargne" and "epargne" match alike.
fn words(text: &str) -> Vec<String> {
    let plain: String = text
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' | 'á' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' | 'í' => 'i',
            'ô' | 'ö' | 'ó' => 'o',
            'ù' | 'û' | 'ü' | 'ú' => 'u',
            'ç' => 'c',
            other => other,
        })
        .collect();
    plain
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_is_owed_and_a_securities_account_holds_no_spending_cash() {
        assert_eq!(
            deduce_level("CREDIT_CARD", None, "Visa"),
            Some(LiquidityLevel::Card)
        );
        assert_eq!(deduce_level("SECURITIES", Some("Livrets"), "PEA"), None);
    }

    #[test]
    fn the_group_then_the_name_tell_savings_from_a_current_account() {
        assert_eq!(
            deduce_level("CASH", None, "Compte courant"),
            Some(LiquidityLevel::Immediate)
        );
        assert_eq!(
            deduce_level("CASH", None, "Livret A"),
            Some(LiquidityLevel::Savings)
        );
        assert_eq!(
            deduce_level("CASH", None, "LDDS"),
            Some(LiquidityLevel::Savings)
        );
        assert_eq!(
            deduce_level("CASH", Some("Épargne"), "Banque en ligne"),
            Some(LiquidityLevel::Savings)
        );
        assert_eq!(
            deduce_level("CASH", None, "PEL 2019"),
            Some(LiquidityLevel::Locked)
        );
        // The group wins over the name.
        assert_eq!(
            deduce_level("CASH", Some("Bloqué"), "Livret"),
            Some(LiquidityLevel::Locked)
        );
    }

    #[test]
    fn whole_words_only() {
        // "pel" inside "Appel" is not a home savings plan.
        assert_eq!(
            deduce_level("CASH", None, "Appel de fonds"),
            Some(LiquidityLevel::Immediate)
        );
    }
}
