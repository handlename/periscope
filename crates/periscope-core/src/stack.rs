//! Stacks of PRs: a PR is stacked on another of the same repository when its
//! base branch is the other's head branch.

use std::collections::HashSet;

use crate::pr::{PrKey, PrSummary};

fn same_repo(a: &PrKey, b: &PrKey) -> bool {
    a.owner == b.owner && a.repo == b.repo
}

/// Whether `child` is stacked directly on `parent`. A head branch in a fork
/// has nothing stacked on it in the base repository.
fn stacked_on(child: &PrSummary, parent: &PrSummary) -> bool {
    child.key != parent.key
        && same_repo(&child.key, &parent.key)
        && !parent.cross_repo
        && !parent.head_ref.is_empty()
        && child.base_ref == parent.head_ref
}

/// The stack `key` is in, taken from `pool`: bottom first, then depth-first
/// up through the PRs stacked on each, lower numbers first, each with its
/// depth. Empty when nothing is stacked on or under `key`.
pub fn stack_of<'a>(key: &PrKey, pool: &'a [PrSummary]) -> Vec<(&'a PrSummary, usize)> {
    let Some(mut bottom) = pool.iter().find(|p| &p.key == key) else {
        return Vec::new();
    };
    let mut seen = HashSet::from([&bottom.key]);
    while let Some(parent) = pool.iter().find(|p| stacked_on(bottom, p)) {
        if !seen.insert(&parent.key) {
            break;
        }
        bottom = parent;
    }
    let mut out = Vec::new();
    let mut placed = HashSet::new();
    let mut todo = vec![(bottom, 0)];
    while let Some((pr, depth)) = todo.pop() {
        if !placed.insert(&pr.key) {
            continue;
        }
        out.push((pr, depth));
        let mut children: Vec<_> = pool.iter().filter(|c| stacked_on(c, pr)).collect();
        children.sort_by_key(|c| std::cmp::Reverse(c.key.number));
        todo.extend(children.into_iter().map(|c| (c, depth + 1)));
    }
    if out.len() < 2 { Vec::new() } else { out }
}

/// `list` split into lone PRs and stacks, a stack at the place of its first
/// member in `list` and in stack order with each member's depth. `pool`
/// holds the PRs the stacks are read from, so a member outside `list` still
/// links those around it.
pub fn order_by_stack<'a>(
    list: &[&'a PrSummary],
    pool: &[PrSummary],
) -> Vec<Vec<(&'a PrSummary, Option<usize>)>> {
    let mut out = Vec::new();
    let mut placed = HashSet::new();
    for pr in list {
        if placed.contains(&pr.key) {
            continue;
        }
        let stack = stack_of(&pr.key, pool);
        if stack.is_empty() {
            placed.insert(pr.key.clone());
            out.push(vec![(*pr, None)]);
            continue;
        }
        let mut unit = Vec::new();
        for (member, depth) in stack {
            if let Some(item) = list.iter().find(|p| p.key == member.key)
                && placed.insert(member.key.clone())
            {
                unit.push((*item, Some(depth)));
            }
        }
        out.push(unit);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pr(number: u64, base: &str, head: &str) -> PrSummary {
        PrSummary {
            key: PrKey::new("acme", "app", number),
            head_sha: String::new(),
            title: String::new(),
            author: String::new(),
            updated_at: String::new(),
            created_at: String::new(),
            reviewers: vec![],
            ci: None,
            is_draft: false,
            base_ref: base.into(),
            head_ref: head.into(),
            cross_repo: false,
        }
    }

    fn numbers(stack: &[(&PrSummary, usize)]) -> Vec<(u64, usize)> {
        stack.iter().map(|(p, d)| (p.key.number, *d)).collect()
    }

    #[test]
    fn a_linear_stack_from_any_member() {
        let pool = [pr(3, "b", "c"), pr(1, "main", "a"), pr(2, "a", "b")];
        let want = vec![(1, 0), (2, 1), (3, 2)];
        for n in 1..=3 {
            let key = PrKey::new("acme", "app", n);
            assert_eq!(numbers(&stack_of(&key, &pool)), want);
        }
    }

    #[test]
    fn a_lone_pr_has_no_stack() {
        let pool = [pr(1, "main", "a"), pr(2, "main", "b")];
        assert!(stack_of(&pool[0].key, &pool).is_empty());
        assert!(stack_of(&PrKey::new("acme", "app", 9), &pool).is_empty());
    }

    #[test]
    fn branches_are_listed_depth_first() {
        let pool = [
            pr(1, "main", "a"),
            pr(5, "a", "c"),
            pr(2, "a", "b"),
            pr(3, "b", "d"),
        ];
        assert_eq!(
            numbers(&stack_of(&pool[3].key, &pool)),
            vec![(1, 0), (2, 1), (3, 2), (5, 1)]
        );
    }

    #[test]
    fn other_repositories_forks_and_cycles() {
        let mut other = pr(2, "a", "b");
        other.key = PrKey::new("acme", "other", 2);
        let mut fork = pr(3, "main", "a");
        fork.cross_repo = true;
        assert!(stack_of(&other.key, &[pr(1, "main", "a"), other.clone()]).is_empty());
        assert!(stack_of(&fork.key, &[fork.clone(), pr(4, "a", "x")]).is_empty());
        let cycle = [pr(1, "b", "a"), pr(2, "a", "b")];
        assert_eq!(numbers(&stack_of(&cycle[0].key, &cycle)).len(), 2);
    }

    #[test]
    fn the_list_keeps_stacks_together() {
        let pool = [
            pr(1, "main", "a"),
            pr(2, "a", "b"),
            pr(3, "b", "c"),
            pr(4, "main", "x"),
        ];
        // 2 is outside the list but still links 1 and 3.
        let list = [&pool[2], &pool[3], &pool[0]];
        let order: Vec<Vec<_>> = order_by_stack(&list, &pool)
            .into_iter()
            .map(|unit| unit.into_iter().map(|(p, d)| (p.key.number, d)).collect())
            .collect();
        assert_eq!(
            order,
            vec![vec![(1, Some(0)), (3, Some(2))], vec![(4, None)]]
        );
    }
}
