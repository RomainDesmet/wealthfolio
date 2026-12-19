/**
 * The income categories left out of the debt ratio once one is ticked (`counted`) or
 * unticked. Leaving a parent out takes its subcategories with it, so they are not listed on
 * their own; counting it again brings them all back.
 */
export function nextExcludedIncome(
  excluded: readonly string[],
  id: string,
  counted: boolean,
  parents: Readonly<Record<string, string | null>>,
): string[] {
  const children = Object.keys(parents).filter((child) => parents[child] === id);
  const without = excluded.filter((other) => other !== id && !children.includes(other));
  return (counted ? without : [...without, id]).sort();
}
