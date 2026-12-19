//! Saved spending view filters (Settings > Spending filters): list them with
//! what they can select, then preview and save one reviewed create, edit or
//! deletion at a time. Storage and the concurrency check stay in the Spending
//! settings service.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;
use wealthfolio_core::accounts::Account;
use wealthfolio_core::taxonomies::Category;
use wealthfolio_spending::settings::{SpendingSavedFilter, SpendingSettings};

use crate::{
    AgentEnvironment, AgentScope, AgentTool, AgentToolAccess, AgentToolError, AgentToolResult,
};

const SPENDING_TAXONOMY: &str = "spending_categories";
/// Selection id that keeps uncategorized spend, as in the Spending views.
const UNCATEGORIZED_ID: &str = "__uncategorized__";
/// Matches the Spending settings limit on saved filter names.
const NAME_MAX_CHARS: usize = 80;
/// Guard against a corrupted taxonomy with a cyclic parent chain.
const MAX_DEPTH: usize = 32;

const SEMANTICS: &str = "A saved filter is a named whitelist the Spending dashboard and insights can apply. accountIds null counts every tracked spending account, including accounts tracked later; a list counts only those accounts. categoryIds null counts every spending category, including categories added later; a list counts only those categories and all their subcategories, and __uncategorized__ keeps uncategorized spend. Income and transfers are never removed by the category selection. Lists are never empty. hideLinkedRefunds leaves refunds linked to their purchase out of the spending lists (the purchase shows its net); totals are unchanged. Saving a filter does not apply it: the user picks it in the Spending views.";

fn invalid(message: &str) -> AgentToolError {
    AgentToolError::InvalidInput(message.to_string())
}

fn malformed() -> AgentToolError {
    invalid("Invalid spending filter change; see the input schema")
}

fn failure() -> AgentToolError {
    AgentToolError::ExecutionFailed("Unable to read the spending filters".into())
}

/// `Some(None)` for an explicit null, `None` (via `#[serde(default)]`) when
/// the field is omitted: in an edit, omitted keeps the stored value.
fn present<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

/// A filter as prepare returns it and commit takes it back. Every field is
/// required so a dropped list is never read as "all".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ReviewedFilter {
    id: String,
    name: String,
    #[serde(deserialize_with = "super::required_nullable")]
    account_ids: Option<Vec<String>>,
    #[serde(deserialize_with = "super::required_nullable")]
    category_ids: Option<Vec<String>>,
    hide_linked_refunds: bool,
}

impl From<SpendingSavedFilter> for ReviewedFilter {
    fn from(filter: SpendingSavedFilter) -> Self {
        Self {
            id: filter.id,
            name: filter.name,
            account_ids: filter.account_ids,
            category_ids: filter.category_ids,
            hide_linked_refunds: filter.hide_linked_refunds,
        }
    }
}

impl From<ReviewedFilter> for SpendingSavedFilter {
    fn from(filter: ReviewedFilter) -> Self {
        Self {
            id: filter.id,
            name: filter.name,
            account_ids: filter.account_ids,
            category_ids: filter.category_ids,
            hide_linked_refunds: filter.hide_linked_refunds,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Change {
    #[serde(deserialize_with = "super::required_nullable")]
    expected: Option<ReviewedFilter>,
    #[serde(deserialize_with = "super::required_nullable")]
    proposed: Option<ReviewedFilter>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FilterChanges {
    name: Option<String>,
    #[serde(default, deserialize_with = "present")]
    account_ids: Option<Option<Vec<String>>>,
    #[serde(default, deserialize_with = "present")]
    category_ids: Option<Option<Vec<String>>>,
    hide_linked_refunds: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PrepareArgs {
    #[serde(deserialize_with = "super::required_nullable")]
    filter_id: Option<String>,
    #[serde(deserialize_with = "super::required_nullable")]
    changes: Option<FilterChanges>,
}

/// What a filter can select, exactly as the Settings dialog offers it: the
/// tracked spending accounts, and the spending categories the settings do not
/// exclude (with their subcategories), plus uncategorized.
struct Options {
    settings: SpendingSettings,
    accounts: Vec<Account>,
    categories: Vec<Category>,
    parents: HashMap<String, Option<String>>,
    /// Names of every account a filter references, tracked or not.
    account_names: HashMap<String, String>,
    /// Names of every spending category, excluded or not.
    category_names: HashMap<String, String>,
}

async fn load_options(env: &dyn AgentEnvironment) -> Result<Options, AgentToolError> {
    let settings = env
        .spending_settings_service()
        .get()
        .await
        .map_err(|_| failure())?;
    let mut wanted: Vec<String> = settings.account_ids.clone();
    for filter in &settings.saved_filters {
        wanted.extend(filter.account_ids.iter().flatten().cloned());
    }
    wanted.sort();
    wanted.dedup();
    let known = if wanted.is_empty() {
        Vec::new()
    } else {
        env.account_service()
            .get_accounts_by_ids(&wanted)
            .map_err(|_| failure())?
    };
    let account_names = known
        .iter()
        .map(|account| (account.id.clone(), account.name.clone()))
        .collect();
    let tracked: HashSet<&str> = settings.account_ids.iter().map(String::as_str).collect();
    let mut accounts: Vec<Account> = known
        .into_iter()
        .filter(|account| tracked.contains(account.id.as_str()))
        .collect();
    accounts.sort_by_key(|account| account.name.to_lowercase());

    let all = env
        .taxonomy_service()
        .get_taxonomy(SPENDING_TAXONOMY)
        .map_err(|_| failure())?
        .map(|taxonomy| taxonomy.categories)
        .unwrap_or_default();
    let category_names = all
        .iter()
        .map(|category| (category.id.clone(), category.name.clone()))
        .collect();
    let all_parents: HashMap<String, Option<String>> = all
        .iter()
        .map(|category| (category.id.clone(), category.parent_id.clone()))
        .collect();
    let excluded: HashSet<String> = settings.excluded_category_ids.iter().cloned().collect();
    let mut categories: Vec<Category> = all
        .into_iter()
        .filter(|category| !has_selected_self_or_ancestor(&category.id, &excluded, &all_parents))
        .collect();
    categories.sort_by_key(|category| category.sort_order);
    let visible: HashSet<&str> = categories.iter().map(|c| c.id.as_str()).collect();
    // As in the Settings tree, a category whose parent is hidden becomes a root.
    let parents = categories
        .iter()
        .map(|category| {
            let parent = category
                .parent_id
                .clone()
                .filter(|parent| visible.contains(parent.as_str()) && *parent != category.id);
            (category.id.clone(), parent)
        })
        .collect();
    Ok(Options {
        settings,
        accounts,
        categories,
        parents,
        account_names,
        category_names,
    })
}

/// Whether `id` or one of its ancestors is in `selected`.
fn has_selected_self_or_ancestor(
    id: &str,
    selected: &HashSet<String>,
    parents: &HashMap<String, Option<String>>,
) -> bool {
    if selected.contains(id) {
        return true;
    }
    has_selected_ancestor(id, selected, parents)
}

fn has_selected_ancestor(
    id: &str,
    selected: &HashSet<String>,
    parents: &HashMap<String, Option<String>>,
) -> bool {
    let mut current = id.to_string();
    for _ in 0..MAX_DEPTH {
        match parents.get(&current).cloned().flatten() {
            Some(parent) if parent != current => {
                if selected.contains(&parent) {
                    return true;
                }
                current = parent;
            }
            _ => return false,
        }
    }
    false
}

impl Options {
    fn account_json(&self, id: &str) -> Value {
        let tracked = self.accounts.iter().any(|account| account.id == id);
        json!({"id": id, "name": self.account_names.get(id), "selectable": tracked})
    }

    fn category_json(&self, id: &str) -> Value {
        if id == UNCATEGORIZED_ID {
            return json!({"id": id, "name": "Uncategorized", "selectable": true});
        }
        json!({"id": id, "name": self.category_names.get(id), "selectable": self.parents.contains_key(id)})
    }

    /// A filter with its account and category names, for review. Ids that are
    /// no longer selectable are flagged; the Spending views ignore them.
    fn describe(&self, filter: &ReviewedFilter) -> Value {
        json!({
            "id": filter.id,
            "name": filter.name,
            "accountIds": filter.account_ids,
            "categoryIds": filter.category_ids,
            "hideLinkedRefunds": filter.hide_linked_refunds,
            "accounts": filter.account_ids.as_ref().map(|ids| ids.iter().map(|id| self.account_json(id)).collect::<Vec<_>>()),
            "categories": filter.category_ids.as_ref().map(|ids| ids.iter().map(|id| self.category_json(id)).collect::<Vec<_>>()),
        })
    }

    fn options_json(&self) -> Value {
        let mut categories: Vec<Value> = self
            .categories
            .iter()
            .map(|category| {
                json!({"id": category.id, "name": category.name, "key": category.key, "parentId": self.parents.get(&category.id).cloned().flatten()})
            })
            .collect();
        categories.push(json!({"id": UNCATEGORIZED_ID, "name": "Uncategorized", "key": UNCATEGORIZED_ID, "parentId": null}));
        json!({
            "accounts": self.accounts.iter().map(|account| json!({"id": account.id, "name": account.name, "currency": account.currency, "accountType": account.account_type})).collect::<Vec<_>>(),
            "categories": categories,
        })
    }

    /// Drops accounts and categories that are no longer selectable, as the
    /// Settings page does before an edit; a list left empty means all again.
    fn sanitize(&self, filter: ReviewedFilter) -> ReviewedFilter {
        let keep = |ids: Option<Vec<String>>, selectable: &dyn Fn(&str) -> bool| {
            ids.map(|ids| {
                ids.into_iter()
                    .filter(|id| selectable(id))
                    .collect::<Vec<_>>()
            })
            .filter(|ids| !ids.is_empty())
        };
        ReviewedFilter {
            account_ids: keep(filter.account_ids, &|id| {
                self.accounts.iter().any(|account| account.id == id)
            }),
            category_ids: keep(filter.category_ids, &|id| {
                id == UNCATEGORIZED_ID || self.parents.contains_key(id)
            }),
            ..filter
        }
    }

    fn stored(&self, id: &str) -> Option<ReviewedFilter> {
        self.settings
            .saved_filters
            .iter()
            .find(|filter| filter.id == id)
            .cloned()
            .map(ReviewedFilter::from)
    }

    /// Checks a proposed filter against the current options and the other
    /// saved filters, and returns it in its stored form: trimmed name, sorted
    /// unique ids, and no category whose parent is already selected (a parent
    /// counts its subcategories).
    fn normalize(&self, filter: ReviewedFilter) -> Result<ReviewedFilter, AgentToolError> {
        let id = filter.id.trim().to_string();
        if id.is_empty() || id.chars().count() > 100 || id.chars().any(char::is_whitespace) {
            return Err(invalid(
                "The filter id must be the nonblank id returned by prepare_spending_filter_change",
            ));
        }
        let name = filter.name.trim().to_string();
        if name.is_empty()
            || name.chars().count() > NAME_MAX_CHARS
            || name.chars().any(char::is_control)
        {
            return Err(invalid(
                "name must be nonblank text of at most 80 characters",
            ));
        }
        let folded = name.to_lowercase();
        if self
            .settings
            .saved_filters
            .iter()
            .any(|other| other.id != id && other.name.trim().to_lowercase() == folded)
        {
            return Err(invalid(
                "Another saved spending filter already has this name; choose a distinct name or edit that filter",
            ));
        }
        let account_ids = match filter.account_ids {
            None => None,
            Some(mut ids) => {
                ids.sort();
                ids.dedup();
                if ids.is_empty() {
                    return Err(invalid(
                        "accountIds must list at least one account; use null for all accounts",
                    ));
                }
                if ids
                    .iter()
                    .any(|id| !self.accounts.iter().any(|account| account.id == *id))
                {
                    return Err(invalid(
                        "accountIds must only hold tracked spending accounts from list_spending_filters options",
                    ));
                }
                Some(ids)
            }
        };
        let category_ids = match filter.category_ids {
            None => None,
            Some(mut ids) => {
                ids.sort();
                ids.dedup();
                if ids.is_empty() {
                    return Err(invalid(
                        "categoryIds must list at least one category; use null for all categories",
                    ));
                }
                if ids
                    .iter()
                    .any(|id| id != UNCATEGORIZED_ID && !self.parents.contains_key(id))
                {
                    return Err(invalid(
                        "categoryIds must only hold spending categories from list_spending_filters options (or __uncategorized__)",
                    ));
                }
                let selected: HashSet<String> = ids.iter().cloned().collect();
                ids.retain(|id| !has_selected_ancestor(id, &selected, &self.parents));
                Some(ids)
            }
        };
        Ok(ReviewedFilter {
            id,
            name,
            account_ids,
            category_ids,
            hide_linked_refunds: filter.hide_linked_refunds,
        })
    }
}

pub struct ListSpendingFilters;

#[async_trait::async_trait]
impl AgentTool for ListSpendingFilters {
    fn name(&self) -> &'static str {
        "list_spending_filters"
    }
    fn description(&self) -> &'static str {
        "List the saved spending filters (Settings > Spending filters) with their account and category names, plus options: everything a filter can select, exactly as the Settings dialog offers it (the tracked spending accounts, and the spending categories not excluded in the Spending settings with their parentId, plus __uncategorized__). A filter's accounts or categories that are no longer selectable are flagged selectable=false; the Spending views ignore them. Also lists excludedCategories, the categories the Spending settings leave out of every spending figure (change them with set_spending_category_exclusions). Use the option ids with prepare_spending_filter_change. get_spending_context gives the same tracked accounts, list_transaction_categories every category of every taxonomy. Read-only; works while Spending is disabled."
    }
    fn input_schema(&self) -> Value {
        json!({"type":"object","properties":{},"additionalProperties":false})
    }
    fn required_scopes(&self) -> &'static [AgentScope] {
        &[AgentScope::SpendingRead]
    }
    fn access_level(&self) -> AgentToolAccess {
        AgentToolAccess::Read
    }
    fn sanitize_args_for_audit(&self, _: &Value) -> Value {
        json!({})
    }
    async fn call(
        &self,
        env: Arc<dyn AgentEnvironment>,
        args: Value,
    ) -> Result<AgentToolResult, AgentToolError> {
        if args.as_object().is_some_and(|args| !args.is_empty()) {
            return Err(invalid("list_spending_filters takes no arguments"));
        }
        let options = load_options(env.as_ref()).await?;
        let filters: Vec<Value> = options
            .settings
            .saved_filters
            .iter()
            .cloned()
            .map(|filter| options.describe(&filter.into()))
            .collect();
        Ok(AgentToolResult {
            content: json!({
                "spendingEnabled": options.settings.enabled,
                "excludedCategories": options.settings.excluded_category_ids.iter().map(|id| json!({"id": id, "name": options.category_names.get(id)})).collect::<Vec<_>>(),
                "filters": filters,
                "options": options.options_json(),
                "semantics": SEMANTICS,
            }),
        })
    }
}

fn changes_schema() -> Value {
    let ids = |what: &str| {
        json!({"anyOf":[
            {"type":"array","minItems":1,"maxItems":200,"items":{"type":"string","minLength":1},"description":format!("Only these {what} (ids from list_spending_filters options).")},
            {"type":"null","description":format!("Every {what}, including ones added later.")}
        ]})
    };
    json!({"type":"object","additionalProperties":false,"properties":{
        "name":{"type":"string","minLength":1,"maxLength":NAME_MAX_CHARS,"description":"Display name, unique among the saved filters (case-insensitive). Required to create."},
        "accountIds":ids("accounts"),
        "categoryIds":ids("categories; a category counts its subcategories, __uncategorized__ keeps uncategorized spend"),
        "hideLinkedRefunds":{"type":"boolean","description":"Leave refunds linked to their purchase out of the spending lists; the purchase then shows what is left to pay. Totals are the same either way. Defaults to false on creation."}
    }})
}

pub struct PrepareSpendingFilterChange;

#[async_trait::async_trait]
impl AgentTool for PrepareSpendingFilterChange {
    fn name(&self) -> &'static str {
        "prepare_spending_filter_change"
    }
    fn description(&self) -> &'static str {
        "Preview one saved spending filter change. Create: filterId null and changes with name (accountIds/categoryIds omitted mean all). Edit: filterId from list_spending_filters and changes holding only the fields to change (omitted fields are kept; null means all). Delete: filterId and changes null. Validates against the current options: tracked spending accounts and non-excluded spending categories only, no empty lists, a unique nonblank name of at most 80 characters. Returns the expected and proposed filters, with names, to pass unchanged to commit_spending_filter_change. One filter per change; prepare and commit each filter in turn. No writes."
    }
    fn input_schema(&self) -> Value {
        json!({"type":"object","additionalProperties":false,"properties":{
            "filterId":{"type":["string","null"],"description":"Saved filter id to edit or delete; null to create a filter."},
            "changes":{"anyOf":[changes_schema(),{"type":"null","description":"Delete the filter."}]}
        },"required":["filterId","changes"]})
    }
    fn required_scopes(&self) -> &'static [AgentScope] {
        &[AgentScope::SpendingRead]
    }
    fn access_level(&self) -> AgentToolAccess {
        AgentToolAccess::Read
    }
    fn sanitize_args_for_audit(&self, _: &Value) -> Value {
        json!({"filterChange":"[redacted]"})
    }
    async fn call(
        &self,
        env: Arc<dyn AgentEnvironment>,
        args: Value,
    ) -> Result<AgentToolResult, AgentToolError> {
        let args: PrepareArgs = serde_json::from_value(args).map_err(|_| malformed())?;
        let options = load_options(env.as_ref()).await?;
        let expected = match &args.filter_id {
            Some(id) => Some(
                options
                    .stored(id)
                    .ok_or_else(|| invalid("filterId is not a saved spending filter"))?,
            ),
            None => None,
        };
        let proposed =
            match (args.changes, &expected) {
                (None, None) => return Err(invalid(
                    "To create a filter pass changes with a name; to delete one pass its filterId",
                )),
                (None, Some(_)) => None,
                (Some(changes), expected) => {
                    let base = expected
                        .clone()
                        .map(|filter| options.sanitize(filter))
                        .unwrap_or_else(|| ReviewedFilter {
                            id: format!("filter-{}", Uuid::new_v4()),
                            name: String::new(),
                            account_ids: None,
                            category_ids: None,
                            hide_linked_refunds: false,
                        });
                    if expected.is_none() && changes.name.is_none() {
                        return Err(invalid("A new filter needs a name"));
                    }
                    Some(
                        options.normalize(ReviewedFilter {
                            name: changes.name.unwrap_or(base.name),
                            account_ids: changes.account_ids.unwrap_or(base.account_ids),
                            category_ids: changes.category_ids.unwrap_or(base.category_ids),
                            hide_linked_refunds: changes
                                .hide_linked_refunds
                                .unwrap_or(base.hide_linked_refunds),
                            id: base.id,
                        })?,
                    )
                }
            };
        let effect = match (&expected, &proposed) {
            (None, _) => "Adds this saved filter after the existing ones.",
            (Some(_), Some(_)) => "Replaces the saved filter; its id and position are kept.",
            (Some(_), None) => "Deletes the saved filter. A view currently using the same selection keeps it as a custom filter.",
        };
        Ok(AgentToolResult {
            content: json!({
                "change": Change { expected: expected.clone(), proposed: proposed.clone() },
                "review": {
                    "before": expected.as_ref().map(|filter| options.describe(filter)),
                    "after": proposed.as_ref().map(|filter| options.describe(filter)),
                },
                "effect": effect,
                "semantics": SEMANTICS,
            }),
        })
    }
}

pub struct CommitSpendingFilterChange;

#[async_trait::async_trait]
impl AgentTool for CommitSpendingFilterChange {
    fn name(&self) -> &'static str {
        "commit_spending_filter_change"
    }
    fn description(&self) -> &'static str {
        "MUTATES data. Save the reviewed change returned by prepare_spending_filter_change: pass its change.expected and change.proposed unchanged. Validates again against the current options, and rejects the change if the saved filter changed since review (re-prepare then). Returns the saved filters. Changes only the saved filter list, never transactions, categories, budgets or which filter a view has applied."
    }
    fn input_schema(&self) -> Value {
        let filter = json!({"type":"object","additionalProperties":false,"properties":{
            "id":{"type":"string"},"name":{"type":"string"},
            "accountIds":{"type":["array","null"],"items":{"type":"string"}},
            "categoryIds":{"type":["array","null"],"items":{"type":"string"}},
            "hideLinkedRefunds":{"type":"boolean"}
        },"required":["id","name","accountIds","categoryIds","hideLinkedRefunds"]});
        json!({"type":"object","additionalProperties":false,"properties":{
            "expected":{"anyOf":[filter.clone(),{"type":"null"}],"description":"change.expected from prepare, unchanged (null for a creation)."},
            "proposed":{"anyOf":[filter,{"type":"null"}],"description":"change.proposed from prepare, unchanged (null for a deletion)."}
        },"required":["expected","proposed"]})
    }
    fn required_scopes(&self) -> &'static [AgentScope] {
        &[AgentScope::SpendingRead, AgentScope::SpendingWrite]
    }
    fn access_level(&self) -> AgentToolAccess {
        AgentToolAccess::Write
    }
    fn sanitize_args_for_audit(&self, _: &Value) -> Value {
        json!({"filterChange":"[redacted]"})
    }
    async fn call(
        &self,
        env: Arc<dyn AgentEnvironment>,
        args: Value,
    ) -> Result<AgentToolResult, AgentToolError> {
        let change: Change = serde_json::from_value(args).map_err(|_| malformed())?;
        let options = load_options(env.as_ref()).await?;
        if let (Some(expected), Some(proposed)) = (&change.expected, &change.proposed) {
            if expected.id != proposed.id {
                return Err(invalid("A filter change keeps the filter id"));
            }
        }
        if change.expected.is_none() && change.proposed.is_none() {
            return Err(malformed());
        }
        let proposed = change
            .proposed
            .map(|filter| options.normalize(filter))
            .transpose()?;
        let saved = env
            .spending_settings_service()
            .apply_saved_filter_change(
                change.expected.map(Into::into),
                proposed.clone().map(Into::into),
            )
            .await
            .map_err(|_| {
                AgentToolError::ExecutionFailed(
                    "Spending filter change rejected; the saved filters changed since review. Prepare it again".into(),
                )
            })?;
        Ok(AgentToolResult {
            content: json!({
                "saved": proposed.as_ref().map(|filter| options.describe(filter)),
                "deleted": proposed.is_none(),
                "filters": saved.saved_filters.into_iter().map(|filter| json!({"id": filter.id, "name": filter.name})).collect::<Vec<_>>(),
            }),
        })
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ExclusionsArgs {
    expected: Vec<String>,
    excluded_category_ids: Vec<String>,
}

/// Which spending categories the Spending settings leave out (Settings >
/// Spending > Categories): one reviewed replacement of the whole list.
pub struct SetSpendingCategoryExclusions;

#[async_trait::async_trait]
impl AgentTool for SetSpendingCategoryExclusions {
    fn name(&self) -> &'static str {
        "set_spending_category_exclusions"
    }
    fn description(&self) -> &'static str {
        "MUTATES data. Replace the spending categories excluded in the Spending settings: an excluded category (with its subcategories) is left out of every spending figure, chart, budget and list, and no saved filter can select it. Pass expected = the current excludedCategories ids from list_spending_filters (or get_spending_context), and excludedCategoryIds = the complete new list (empty to exclude nothing). Rejected if the list changed since it was read. Ids must be spending categories (list_transaction_categories, taxonomy spending_categories). Confirm the change with the user first: it changes every spending total."
    }
    fn input_schema(&self) -> Value {
        let ids = json!({"type":"array","maxItems":500,"items":{"type":"string","minLength":1}});
        json!({"type":"object","additionalProperties":false,"properties":{
            "expected":{"allOf":[ids.clone()],"description":"The current excluded category ids, as read."},
            "excludedCategoryIds":{"allOf":[ids],"description":"The complete new list of excluded spending category ids."}
        },"required":["expected","excludedCategoryIds"]})
    }
    fn required_scopes(&self) -> &'static [AgentScope] {
        &[AgentScope::SpendingRead, AgentScope::SpendingWrite]
    }
    fn access_level(&self) -> AgentToolAccess {
        AgentToolAccess::Write
    }
    fn sanitize_args_for_audit(&self, _: &Value) -> Value {
        json!({"exclusions":"[redacted]"})
    }
    async fn call(
        &self,
        env: Arc<dyn AgentEnvironment>,
        args: Value,
    ) -> Result<AgentToolResult, AgentToolError> {
        let args: ExclusionsArgs = serde_json::from_value(args)
            .map_err(|_| invalid("Invalid exclusions change; see the input schema"))?;
        let options = load_options(env.as_ref()).await?;
        if args
            .excluded_category_ids
            .iter()
            .any(|id| !options.category_names.contains_key(id))
        {
            return Err(invalid(
                "excludedCategoryIds must only hold spending category ids",
            ));
        }
        let saved = env
            .spending_settings_service()
            .apply_excluded_categories_change(args.expected, args.excluded_category_ids)
            .await
            .map_err(|_| {
                AgentToolError::ExecutionFailed(
                    "Exclusions change rejected; the excluded categories changed since they were read. Read them again".into(),
                )
            })?;
        Ok(AgentToolResult {
            content: json!({
                "excludedCategories": saved.excluded_category_ids.iter().map(|id| json!({"id": id, "name": options.category_names.get(id)})).collect::<Vec<_>>(),
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::AgentToolCatalog;
    use crate::scope::AgentScopeSet;
    use std::sync::Mutex;
    use wealthfolio_core::accounts::{AccountServiceTrait, AccountUpdate, NewAccount};
    use wealthfolio_core::taxonomies::{
        AssetTaxonomyAssignment, CategoryReferences, NewAssetTaxonomyAssignment, NewCategory,
        NewTaxonomy, Taxonomy, TaxonomyServiceTrait, TaxonomyWithCategories,
    };
    use wealthfolio_spending::settings::{
        SpendingSettingsRepositoryTrait, SpendingSettingsService, SpendingSettingsUpdate,
    };

    #[derive(Default)]
    struct MemoryRepo(Mutex<HashMap<String, String>>);

    #[async_trait::async_trait]
    impl SpendingSettingsRepositoryTrait for MemoryRepo {
        async fn get_setting(&self, key: &str) -> anyhow::Result<Option<String>> {
            Ok(self.0.lock().unwrap().get(key).cloned())
        }
        async fn set_setting(&self, key: &str, value: &str) -> anyhow::Result<()> {
            self.0
                .lock()
                .unwrap()
                .insert(key.to_string(), value.to_string());
            Ok(())
        }
        async fn set_settings(&self, values: Vec<(String, String)>) -> anyhow::Result<()> {
            self.0.lock().unwrap().extend(values);
            Ok(())
        }
    }

    struct Accounts(Vec<Account>);

    #[async_trait::async_trait]
    impl AccountServiceTrait for Accounts {
        async fn create_account(&self, _: NewAccount) -> wealthfolio_core::Result<Account> {
            unimplemented!()
        }
        async fn update_account(&self, _: AccountUpdate) -> wealthfolio_core::Result<Account> {
            unimplemented!()
        }
        async fn delete_account(&self, _: &str) -> wealthfolio_core::Result<()> {
            unimplemented!()
        }
        fn get_account(&self, _: &str) -> wealthfolio_core::Result<Account> {
            unimplemented!()
        }
        fn list_accounts(
            &self,
            _: Option<bool>,
            _: Option<bool>,
            _: Option<&[String]>,
        ) -> wealthfolio_core::Result<Vec<Account>> {
            unimplemented!()
        }
        fn get_all_accounts(&self) -> wealthfolio_core::Result<Vec<Account>> {
            unimplemented!()
        }
        fn get_active_accounts(&self) -> wealthfolio_core::Result<Vec<Account>> {
            unimplemented!()
        }
        fn get_accounts_by_ids(&self, ids: &[String]) -> wealthfolio_core::Result<Vec<Account>> {
            Ok(self
                .0
                .iter()
                .filter(|account| ids.contains(&account.id))
                .cloned()
                .collect())
        }
        fn get_non_archived_accounts(&self) -> wealthfolio_core::Result<Vec<Account>> {
            unimplemented!()
        }
        fn get_active_non_archived_accounts(&self) -> wealthfolio_core::Result<Vec<Account>> {
            unimplemented!()
        }
        fn get_base_currency(&self) -> Option<String> {
            None
        }
    }

    struct Categories(Vec<Category>);

    #[async_trait::async_trait]
    impl TaxonomyServiceTrait for Categories {
        fn get_taxonomies(&self) -> wealthfolio_core::Result<Vec<Taxonomy>> {
            unimplemented!()
        }
        fn get_taxonomy(
            &self,
            id: &str,
        ) -> wealthfolio_core::Result<Option<TaxonomyWithCategories>> {
            assert_eq!(id, SPENDING_TAXONOMY);
            let time = chrono::DateTime::from_timestamp(0, 0).unwrap().naive_utc();
            Ok(Some(TaxonomyWithCategories {
                taxonomy: Taxonomy {
                    id: id.into(),
                    name: "Spending".into(),
                    color: "#808080".into(),
                    description: None,
                    is_system: true,
                    is_single_select: true,
                    sort_order: 0,
                    created_at: time,
                    updated_at: time,
                    scope: "activity".into(),
                },
                categories: self.0.clone(),
            }))
        }
        fn get_taxonomies_with_categories(
            &self,
        ) -> wealthfolio_core::Result<Vec<TaxonomyWithCategories>> {
            unimplemented!()
        }
        async fn create_taxonomy(&self, _: NewTaxonomy) -> wealthfolio_core::Result<Taxonomy> {
            unimplemented!()
        }
        async fn update_taxonomy(&self, _: Taxonomy) -> wealthfolio_core::Result<Taxonomy> {
            unimplemented!()
        }
        async fn delete_taxonomy(&self, _: &str) -> wealthfolio_core::Result<usize> {
            unimplemented!()
        }
        fn get_category_references(
            &self,
            _: &str,
            _: &str,
        ) -> wealthfolio_core::Result<CategoryReferences> {
            unimplemented!()
        }
        async fn create_category(&self, _: NewCategory) -> wealthfolio_core::Result<Category> {
            unimplemented!()
        }
        async fn update_category(&self, _: Category) -> wealthfolio_core::Result<Category> {
            unimplemented!()
        }
        async fn update_category_reviewed(
            &self,
            _: Category,
            _: Category,
        ) -> wealthfolio_core::Result<Category> {
            unimplemented!()
        }
        async fn delete_category_reviewed(&self, _: Category) -> wealthfolio_core::Result<usize> {
            unimplemented!()
        }
        async fn delete_category(&self, _: &str, _: &str) -> wealthfolio_core::Result<usize> {
            unimplemented!()
        }
        async fn move_category(
            &self,
            _: &str,
            _: &str,
            _: Option<String>,
            _: i32,
        ) -> wealthfolio_core::Result<Category> {
            unimplemented!()
        }
        async fn import_taxonomy_json(&self, _: &str) -> wealthfolio_core::Result<Taxonomy> {
            unimplemented!()
        }
        fn export_taxonomy_json(&self, _: &str) -> wealthfolio_core::Result<String> {
            unimplemented!()
        }
        fn get_asset_assignments(
            &self,
            _: &str,
        ) -> wealthfolio_core::Result<Vec<AssetTaxonomyAssignment>> {
            unimplemented!()
        }
        fn get_category_assignments(
            &self,
            _: &str,
            _: &str,
        ) -> wealthfolio_core::Result<Vec<AssetTaxonomyAssignment>> {
            unimplemented!()
        }
        async fn assign_asset_to_category(
            &self,
            _: NewAssetTaxonomyAssignment,
        ) -> wealthfolio_core::Result<AssetTaxonomyAssignment> {
            unimplemented!()
        }
        async fn replace_asset_taxonomy_assignments(
            &self,
            _: &str,
            _: &str,
            _: Vec<NewAssetTaxonomyAssignment>,
        ) -> wealthfolio_core::Result<Vec<AssetTaxonomyAssignment>> {
            unimplemented!()
        }
        async fn remove_asset_assignment(&self, _: &str) -> wealthfolio_core::Result<usize> {
            unimplemented!()
        }
    }

    struct FilterEnv {
        settings: Arc<SpendingSettingsService>,
        accounts: Arc<Accounts>,
        categories: Arc<Categories>,
    }

    #[async_trait::async_trait]
    impl AgentEnvironment for FilterEnv {
        fn base_currency(&self) -> String {
            "EUR".to_string()
        }
        fn account_service(&self) -> Arc<dyn AccountServiceTrait> {
            self.accounts.clone()
        }
        fn taxonomy_service(&self) -> Arc<dyn TaxonomyServiceTrait> {
            self.categories.clone()
        }
        fn spending_settings_service(&self) -> Arc<SpendingSettingsService> {
            self.settings.clone()
        }
        crate::tools::test_support::unreachable_services!(@each
            activity_service: dyn wealthfolio_core::activities::ActivityServiceTrait,
            holdings_service: dyn wealthfolio_core::portfolio::holdings::HoldingsServiceTrait,
            valuation_service: dyn wealthfolio_core::portfolio::valuation::ValuationServiceTrait,
            goal_service: dyn wealthfolio_core::goals::GoalServiceTrait,
            settings_service: dyn wealthfolio_core::settings::SettingsServiceTrait,
            quote_service: dyn wealthfolio_core::quotes::QuoteServiceTrait,
            asset_service: dyn wealthfolio_core::assets::AssetServiceTrait,
            allocation_service: dyn wealthfolio_core::portfolio::allocation::AllocationServiceTrait,
            performance_service: dyn wealthfolio_core::portfolio::performance::PerformanceServiceTrait,
            income_service: dyn wealthfolio_core::portfolio::income::IncomeServiceTrait,
            health_service: dyn wealthfolio_core::health::HealthServiceTrait,
            portfolio_service: dyn wealthfolio_core::portfolios::PortfolioServiceTrait,
            net_worth_service: dyn wealthfolio_core::portfolio::net_worth::NetWorthServiceTrait,
            contribution_limit_service: dyn wealthfolio_core::limits::ContributionLimitServiceTrait,
            cash_activity_service: dyn wealthfolio_spending::cash_activities::CashActivityServiceTrait,
            categorization_rules_service: dyn wealthfolio_spending::categorization_rules::CategorizationRulesServiceTrait,
            budget_service: dyn wealthfolio_spending::budget::BudgetServiceTrait,
            spending_events_service: dyn wealthfolio_spending::events::EventsServiceTrait,
            spending_analytics_service: dyn wealthfolio_spending::analytics::AnalyticsServiceTrait,
            spending_insight_service: dyn wealthfolio_spending::insight::InsightServiceTrait,
        );
    }

    fn account(id: &str, name: &str) -> Account {
        Account {
            id: id.into(),
            name: name.into(),
            account_type: "CASH".into(),
            currency: "EUR".into(),
            ..Account::default()
        }
    }

    fn category(id: &str, parent: Option<&str>, sort_order: i32) -> Category {
        let time = chrono::DateTime::from_timestamp(0, 0).unwrap().naive_utc();
        Category {
            id: id.into(),
            taxonomy_id: SPENDING_TAXONOMY.into(),
            parent_id: parent.map(Into::into),
            name: format!("Name of {id}"),
            key: id.into(),
            color: "#808080".into(),
            description: None,
            sort_order,
            created_at: time,
            updated_at: time,
            icon: None,
        }
    }

    /// Two tracked accounts and one that is not tracked; a food tree, a tax
    /// category, and an excluded transfers tree.
    async fn env() -> Arc<FilterEnv> {
        let settings = Arc::new(SpendingSettingsService::new(
            Arc::new(MemoryRepo::default()),
        ));
        settings
            .update(SpendingSettingsUpdate {
                enabled: Some(true),
                account_ids: Some(vec!["acc-main".into(), "acc-joint".into()]),
                excluded_category_ids: Some(vec!["transfers".into()]),
                saved_filters: None,
            })
            .await
            .unwrap();
        Arc::new(FilterEnv {
            settings,
            accounts: Arc::new(Accounts(vec![
                account("acc-main", "Main"),
                account("acc-joint", "Joint"),
                account("acc-broker", "Broker"),
            ])),
            categories: Arc::new(Categories(vec![
                category("food", None, 1),
                category("groceries", Some("food"), 2),
                category("restaurants", Some("food"), 3),
                category("taxes", None, 4),
                category("transfers", None, 5),
                category("transfer-out", Some("transfers"), 6),
            ])),
        })
    }

    fn writer() -> AgentScopeSet {
        AgentScopeSet::from_strs(["spending:read", "spending:write"])
    }

    async fn call(env: &Arc<FilterEnv>, name: &str, args: Value) -> Result<Value, AgentToolError> {
        AgentToolCatalog::mcp_catalog()
            .execute(env.clone(), &writer(), name, args)
            .await
            .map(|result| result.content)
    }

    async fn prepare(env: &Arc<FilterEnv>, args: Value) -> Result<Value, AgentToolError> {
        call(env, "prepare_spending_filter_change", args).await
    }

    async fn save(env: &Arc<FilterEnv>, args: Value) -> Value {
        let prepared = prepare(env, args).await.unwrap();
        call(
            env,
            "commit_spending_filter_change",
            prepared["change"].clone(),
        )
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn exclusions_change_from_the_listed_list_and_free_categories_for_filters() {
        let env = env().await;
        let listed = call(&env, "list_spending_filters", json!({}))
            .await
            .unwrap();
        assert_eq!(listed["excludedCategories"][0]["id"], "transfers");
        // A filter cannot select an excluded category...
        assert!(prepare(
            &env,
            json!({"filterId": null, "changes": {"name": "Moves", "categoryIds": ["transfers"]}})
        )
        .await
        .is_err());
        // ...a stale read or an unknown id is refused...
        assert!(call(
            &env,
            "set_spending_category_exclusions",
            json!({"expected": [], "excludedCategoryIds": []})
        )
        .await
        .is_err());
        assert!(call(
            &env,
            "set_spending_category_exclusions",
            json!({"expected": ["transfers"], "excludedCategoryIds": ["nope"]})
        )
        .await
        .is_err());
        // ...and once it is no longer excluded, it can be.
        let changed = call(
            &env,
            "set_spending_category_exclusions",
            json!({"expected": ["transfers"], "excludedCategoryIds": []}),
        )
        .await
        .unwrap();
        assert_eq!(changed["excludedCategories"], json!([]));
        save(
            &env,
            json!({"filterId": null, "changes": {"name": "Moves", "categoryIds": ["transfers"]}}),
        )
        .await;
    }

    #[tokio::test]
    async fn list_offers_exactly_the_settings_dialog_choices() {
        let env = env().await;
        let listed = call(&env, "list_spending_filters", json!({}))
            .await
            .unwrap();
        assert_eq!(listed["spendingEnabled"], true);
        assert_eq!(listed["filters"], json!([]));
        let accounts: Vec<&str> = listed["options"]["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a["name"].as_str().unwrap())
            .collect();
        assert_eq!(accounts, ["Joint", "Main"], "tracked accounts, by name");
        let categories: Vec<(&str, Value)> = listed["options"]["categories"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| (c["id"].as_str().unwrap(), c["parentId"].clone()))
            .collect();
        assert_eq!(
            categories,
            [
                ("food", Value::Null),
                ("groceries", json!("food")),
                ("restaurants", json!("food")),
                ("taxes", Value::Null),
                (UNCATEGORIZED_ID, Value::Null),
            ],
            "excluded categories leave with their subcategories"
        );
        assert!(call(&env, "list_spending_filters", json!({"x": 1}))
            .await
            .is_err());
    }

    #[tokio::test]
    async fn create_normalizes_like_the_settings_page_and_lists_names() {
        let env = env().await;
        let saved = save(
            &env,
            json!({"filterId": null, "changes": {
                "name": "  Dépenses du quotidien ",
                "accountIds": ["acc-main", "acc-joint", "acc-main"],
                "categoryIds": ["groceries", "food", UNCATEGORIZED_ID]
            }}),
        )
        .await;
        assert_eq!(saved["deleted"], false);
        let stored = env.settings.get().await.unwrap().saved_filters;
        assert_eq!(stored.len(), 1);
        assert!(stored[0].id.starts_with("filter-"));
        assert_eq!(stored[0].name, "Dépenses du quotidien");
        assert_eq!(
            stored[0].account_ids,
            Some(vec!["acc-joint".into(), "acc-main".into()])
        );
        // A parent counts its subcategories, so the child is redundant.
        assert_eq!(
            stored[0].category_ids,
            Some(vec![UNCATEGORIZED_ID.into(), "food".into()])
        );

        // Omitted lists mean every account and every category.
        save(
            &env,
            json!({"filterId": null, "changes": {"name": "Impôts", "categoryIds": ["taxes"]}}),
        )
        .await;
        let listed = call(&env, "list_spending_filters", json!({}))
            .await
            .unwrap();
        let taxes = &listed["filters"][1];
        assert_eq!(taxes["accountIds"], Value::Null);
        assert_eq!(taxes["accounts"], Value::Null);
        assert_eq!(
            taxes["categories"],
            json!([{"id": "taxes", "name": "Name of taxes", "selectable": true}])
        );
        assert_eq!(listed["filters"][0]["accounts"][0]["name"], "Joint");
    }

    #[tokio::test]
    async fn edit_keeps_omitted_fields_and_delete_removes_the_filter() {
        let env = env().await;
        save(
            &env,
            json!({"filterId": null, "changes": {"name": "Courses", "accountIds": ["acc-main"], "categoryIds": ["groceries"]}}),
        )
        .await;
        let id = env.settings.get().await.unwrap().saved_filters[0]
            .id
            .clone();

        save(
            &env,
            json!({"filterId": id, "changes": {"name": "Supermarché"}}),
        )
        .await;
        let stored = env.settings.get().await.unwrap().saved_filters[0].clone();
        assert_eq!(stored.id, id);
        assert_eq!(stored.name, "Supermarché");
        assert_eq!(stored.account_ids, Some(vec!["acc-main".into()]));
        assert_eq!(stored.category_ids, Some(vec!["groceries".into()]));

        save(
            &env,
            json!({"filterId": id, "changes": {"accountIds": null}}),
        )
        .await;
        let stored = env.settings.get().await.unwrap().saved_filters[0].clone();
        assert_eq!(stored.account_ids, None, "null means all accounts");
        assert_eq!(stored.category_ids, Some(vec!["groceries".into()]));

        let deleted = save(&env, json!({"filterId": id, "changes": null})).await;
        assert_eq!(deleted["deleted"], true);
        assert!(env.settings.get().await.unwrap().saved_filters.is_empty());
    }

    #[tokio::test]
    async fn edit_drops_choices_that_are_no_longer_selectable() {
        let env = env().await;
        env.settings
            .update(SpendingSettingsUpdate {
                enabled: None,
                account_ids: None,
                excluded_category_ids: None,
                saved_filters: Some(vec![SpendingSavedFilter {
                    id: "f1".into(),
                    name: "Old".into(),
                    account_ids: Some(vec!["acc-broker".into(), "acc-gone".into()]),
                    category_ids: Some(vec!["taxes".into(), "transfers".into()]),
                    hide_linked_refunds: true,
                }]),
            })
            .await
            .unwrap();
        let listed = call(&env, "list_spending_filters", json!({}))
            .await
            .unwrap();
        assert_eq!(
            listed["filters"][0]["accounts"],
            json!([
                {"id": "acc-broker", "name": "Broker", "selectable": false},
                {"id": "acc-gone", "name": null, "selectable": false}
            ])
        );
        assert_eq!(
            listed["filters"][0]["categories"][1]["selectable"], false,
            "excluded category"
        );
        save(
            &env,
            json!({"filterId": "f1", "changes": {"name": "Renamed"}}),
        )
        .await;
        let stored = env.settings.get().await.unwrap().saved_filters[0].clone();
        assert_eq!(stored.account_ids, None, "nothing selectable left: all");
        assert!(stored.hide_linked_refunds, "an omitted toggle is kept");
        assert_eq!(listed["filters"][0]["hideLinkedRefunds"], true);
        save(
            &env,
            json!({"filterId": "f1", "changes": {"hideLinkedRefunds": false}}),
        )
        .await;
        let stored = env.settings.get().await.unwrap().saved_filters[0].clone();
        assert!(!stored.hide_linked_refunds);
        assert_eq!(stored.name, "Renamed");
        assert_eq!(stored.category_ids, Some(vec!["taxes".into()]));
    }

    #[tokio::test]
    async fn invalid_changes_are_rejected_without_echoing_input() {
        let env = env().await;
        save(
            &env,
            json!({"filterId": null, "changes": {"name": "Private Name"}}),
        )
        .await;
        for args in [
            json!({"filterId": null, "changes": {"name": "x", "accountIds": ["acc-broker"]}}),
            json!({"filterId": null, "changes": {"name": "x", "accountIds": ["private-unknown"]}}),
            json!({"filterId": null, "changes": {"name": "x", "accountIds": []}}),
            json!({"filterId": null, "changes": {"name": "x", "categoryIds": ["transfer-out"]}}),
            json!({"filterId": null, "changes": {"name": "x", "categoryIds": ["private-unknown"]}}),
            json!({"filterId": null, "changes": {"name": "x", "categoryIds": []}}),
            json!({"filterId": null, "changes": {"name": "   "}}),
            json!({"filterId": null, "changes": {"name": "x".repeat(81)}}),
            json!({"filterId": null, "changes": {"name": " private name "}}),
            json!({"filterId": null, "changes": {"categoryIds": ["taxes"]}}),
            json!({"filterId": null, "changes": null}),
            json!({"filterId": "private-unknown", "changes": null}),
            json!({"filterId": null}),
            json!({"filterId": null, "changes": {"name": "x", "private": true}}),
        ] {
            let error = prepare(&env, args.clone()).await.unwrap_err();
            assert!(
                matches!(error, AgentToolError::InvalidInput(_)),
                "{args}: {error}"
            );
            assert!(
                !error.to_string().to_lowercase().contains("private"),
                "{error}"
            );
        }
        assert_eq!(env.settings.get().await.unwrap().saved_filters.len(), 1);
    }

    #[tokio::test]
    async fn commit_rejects_stale_reviews_and_replays() {
        let env = env().await;
        let created = prepare(
            &env,
            json!({"filterId": null, "changes": {"name": "Courses"}}),
        )
        .await
        .unwrap();
        call(
            &env,
            "commit_spending_filter_change",
            created["change"].clone(),
        )
        .await
        .unwrap();
        // Replaying a creation would duplicate the filter: rejected.
        let replay = call(
            &env,
            "commit_spending_filter_change",
            created["change"].clone(),
        )
        .await;
        assert!(matches!(replay, Err(AgentToolError::ExecutionFailed(_))));

        let id = env.settings.get().await.unwrap().saved_filters[0]
            .id
            .clone();
        let rename = prepare(&env, json!({"filterId": id, "changes": {"name": "A"}}))
            .await
            .unwrap();
        let delete = prepare(&env, json!({"filterId": id, "changes": null}))
            .await
            .unwrap();
        call(
            &env,
            "commit_spending_filter_change",
            rename["change"].clone(),
        )
        .await
        .unwrap();
        // The deletion was reviewed against the old name.
        let stale = call(
            &env,
            "commit_spending_filter_change",
            delete["change"].clone(),
        )
        .await;
        assert!(matches!(stale, Err(AgentToolError::ExecutionFailed(_))));
        assert_eq!(env.settings.get().await.unwrap().saved_filters[0].name, "A");

        // A proposal edited after review is validated again.
        let mut change = prepare(&env, json!({"filterId": id, "changes": {"name": "B"}}))
            .await
            .unwrap()["change"]
            .clone();
        change["proposed"]["accountIds"] = json!(["acc-broker"]);
        let error = call(&env, "commit_spending_filter_change", change.clone()).await;
        assert!(matches!(error, Err(AgentToolError::InvalidInput(_))));
        // A dropped list is never read as "all".
        change["proposed"]
            .as_object_mut()
            .unwrap()
            .remove("accountIds");
        let error = call(&env, "commit_spending_filter_change", change).await;
        assert!(matches!(error, Err(AgentToolError::InvalidInput(_))));
    }

    #[tokio::test]
    async fn writes_need_spending_write_and_reads_spending_read() {
        let env = env().await;
        let catalog = AgentToolCatalog::mcp_catalog();
        let reader = AgentScopeSet::from_strs(["spending:read"]);
        for name in ["list_spending_filters", "prepare_spending_filter_change"] {
            let tool = catalog.get(name).unwrap();
            assert_eq!(tool.required_scopes(), [AgentScope::SpendingRead]);
            assert_eq!(tool.access_level(), AgentToolAccess::Read);
        }
        let commit = catalog.get("commit_spending_filter_change").unwrap();
        assert_eq!(
            commit.required_scopes(),
            [AgentScope::SpendingRead, AgentScope::SpendingWrite]
        );
        assert_eq!(commit.access_level(), AgentToolAccess::Write);
        let prepared = catalog
            .execute(
                env.clone(),
                &reader,
                "prepare_spending_filter_change",
                json!({"filterId": null, "changes": {"name": "Courses"}}),
            )
            .await
            .unwrap();
        let denied = catalog
            .execute(
                env.clone(),
                &reader,
                "commit_spending_filter_change",
                prepared.content["change"].clone(),
            )
            .await
            .unwrap_err();
        assert!(matches!(denied, AgentToolError::ScopeDenied { .. }));
        assert!(env.settings.get().await.unwrap().saved_filters.is_empty());
        assert!(AgentToolCatalog::assistant_catalog()
            .get("commit_spending_filter_change")
            .is_none());
    }
}
