//! Three-way merge of one photo record both sides changed, field by field (features.md
//! "Conflicting edits of a photo's details"). A field only one side changed takes that side's
//! value; flag bits merge bit by bit, apart from the rotation's two, which are one value; a field both set to different values takes the value set
//! last and is reported, and for the details a person sets the other value is kept on the record
//! as an unresolved conflict.

use std::collections::{BTreeMap, BTreeSet};

use crate::cbor::Value;
use crate::tree::photo_index::{PhotoRecord, field, flag, value_bytes};

type Versions = Vec<(Option<Value>, u64)>;

/// The unresolved values of `a` and `b` against `ancestor`'s, per field: one either side
/// resolved is gone, one either side gained is in.
fn merge_lists(ancestor: &BTreeMap<u64, Versions>, a: &BTreeMap<u64, Versions>, b: &BTreeMap<u64, Versions>) -> BTreeMap<u64, Versions> {
    let has = |m: &BTreeMap<u64, Versions>, n: u64, v: &Option<Value>| m.get(&n).is_some_and(|l| l.iter().any(|(x, _)| x == v));
    let mut out: BTreeMap<u64, Versions> = BTreeMap::new();
    for (n, list) in a.iter().chain(b.iter()) {
        for (v, t) in list {
            let kept = if has(ancestor, *n, v) { has(a, *n, v) && has(b, *n, v) } else { true };
            let slot = out.entry(*n).or_default();
            if kept && !slot.iter().any(|(x, _)| x == v) {
                slot.push((v.clone(), *t));
            }
        }
    }
    out
}

/// The merged fields of `keep` and `other` since `ancestor`, and the numbers of the fields that
/// clashed, in order. `keep` only decides what neither the times nor the values can.
pub fn merge_fields(ancestor: Option<&PhotoRecord>, keep: &PhotoRecord, other: &PhotoRecord) -> (BTreeMap<u64, Value>, Vec<u64>) {
    let none = PhotoRecord { key: String::new(), fields: BTreeMap::new() };
    let a = ancestor.unwrap_or(&none);
    let (kt, ot) = (keep.times(), other.times());
    let mut numbers: BTreeSet<u64> = keep.fields.keys().chain(other.fields.keys()).chain(a.fields.keys()).copied().collect();
    numbers.remove(&field::TIMES);
    numbers.remove(&field::CONFLICTS);
    let mut merged = PhotoRecord { key: String::new(), fields: BTreeMap::new() };
    let mut times = BTreeMap::new();
    let mut clashes = Vec::new();
    let mut lost: Vec<(u64, Option<Value>, u64)> = Vec::new();
    for number in numbers {
        let (av, kv, ov) = (a.fields.get(&number), keep.fields.get(&number), other.fields.get(&number));
        let (k_at, o_at) = (kt.get(&number).copied(), ot.get(&number).copied());
        let (chosen, at) = if number == field::FLAGS {
            let bits = |v: Option<&Value>| v.and_then(Value::as_u64).unwrap_or(0);
            let changed_by_other = bits(av) ^ bits(ov);
            let mut flags = (bits(kv) & !changed_by_other) | (bits(ov) & changed_by_other);
            let turns = |v: Option<&Value>| bits(v) & flag::ROTATION;
            if turns(kv) != turns(av) && turns(ov) != turns(av) {
                flags = (flags & !flag::ROTATION) | turns(kv).max(turns(ov));
            }
            ((flags != 0).then_some(Value::Uint(flags)), None)
        } else if kv == ov {
            (kv.cloned(), k_at.max(o_at))
        } else if ov == av {
            (kv.cloned(), k_at)
        } else if kv == av {
            (ov.cloned(), o_at)
        } else {
            clashes.push(number);
            let keep_wins = (k_at.unwrap_or(0), value_bytes(kv)) >= (o_at.unwrap_or(0), value_bytes(ov));
            let ((win, win_at), (lose, lose_at)) = if keep_wins { ((kv, k_at), (ov, o_at)) } else { ((ov, o_at), (kv, k_at)) };
            if field::USER.contains(&number) {
                lost.push((number, lose.cloned(), lose_at.unwrap_or(0)));
            }
            (win.cloned(), win_at)
        };
        if let Some(v) = chosen {
            merged.fields.insert(number, v);
        }
        if let Some(at) = at {
            times.insert(number, at);
        }
    }
    let mut conflicts = merge_lists(&a.conflicts(), &keep.conflicts(), &other.conflicts());
    for (number, value, at) in lost {
        let slot = conflicts.entry(number).or_default();
        if !slot.iter().any(|(v, _)| *v == value) {
            slot.push((value, at));
        }
    }
    for (number, list) in conflicts.iter_mut() {
        let shown = merged.fields.get(number).cloned();
        list.retain(|(v, _)| *v != shown);
    }
    merged.set_times(&times);
    merged.set_conflicts(&conflicts);
    (merged.fields, clashes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(fields: &[(u64, u64)]) -> PhotoRecord {
        PhotoRecord { key: "k".into(), fields: fields.iter().map(|(n, v)| (*n, Value::Uint(*v))).collect() }
    }

    fn timed(fields: &[(u64, u64, u64)]) -> PhotoRecord {
        let mut r = rec(&fields.iter().map(|(n, v, _)| (*n, *v)).collect::<Vec<_>>());
        r.set_times(&fields.iter().map(|(n, _, t)| (*n, *t)).collect());
        r
    }

    #[test]
    fn each_side_keeps_its_own_change_and_a_clash_goes_to_the_higher_value_without_times() {
        let (a, k, o) = (rec(&[(10, 1), (11, 1), (112, 1)]), rec(&[(10, 2), (11, 1), (112, 5)]), rec(&[(10, 1), (11, 3), (112, 6)]));
        let (merged, clashes) = merge_fields(Some(&a), &k, &o);
        assert_eq!(merged, rec(&[(10, 2), (11, 3), (112, 6)]).fields);
        assert_eq!(clashes, vec![112]);
    }

    #[test]
    fn flag_bits_merge_bit_by_bit_and_clear_to_nothing() {
        let f = field::FLAGS;
        let (merged, clashes) = merge_fields(Some(&rec(&[(f, 0b011)])), &rec(&[(f, 0b111)]), &rec(&[(f, 0b010)]));
        assert_eq!(merged, rec(&[(f, 0b110)]).fields);
        assert!(clashes.is_empty());
        let (merged, _) = merge_fields(Some(&rec(&[(f, 0b1)])), &rec(&[(f, 0b1)]), &rec(&[]));
        assert!(merged.is_empty());
    }

    #[test]
    fn a_rotation_set_on_both_sides_is_one_of_them_not_their_bits_together() {
        let f = field::FLAGS;
        let (merged, _) = merge_fields(Some(&rec(&[(f, 1)])), &rec(&[(f, 1 | flag::ROTATE1)]), &rec(&[(f, 1 | flag::ROTATE2)]));
        assert_eq!(merged, rec(&[(f, 1 | flag::ROTATE2)]).fields);
        let (merged, _) = merge_fields(Some(&rec(&[(f, flag::ROTATION)])), &rec(&[(f, flag::ROTATE1)]), &rec(&[(f, flag::ROTATION | 1)]));
        assert_eq!(merged, rec(&[(f, flag::ROTATE1 | 1)]).fields, "only one side turned it");
    }

    #[test]
    fn the_value_set_last_is_shown_and_a_persons_detail_keeps_the_other() {
        let s = field::STACK;
        let a = rec(&[]);
        let (early, late) = (timed(&[(s, 1, 10)]), timed(&[(s, 2, 20)]));
        for (k, o) in [(&early, &late), (&late, &early)] {
            let merged = PhotoRecord { key: "k".into(), fields: merge_fields(Some(&a), k, o).0 };
            assert_eq!(merged.fields[&s], Value::Uint(2));
            assert_eq!(merged.times()[&s], 20);
            assert_eq!(merged.conflicts()[&s], vec![(Some(Value::Uint(1)), 10)]);
        }
        let (merged, _) = merge_fields(Some(&a), &timed(&[(field::THUMB, 1, 10)]), &timed(&[(field::THUMB, 2, 20)]));
        let merged = PhotoRecord { key: "k".into(), fields: merged };
        assert_eq!(merged.fields[&field::THUMB], Value::Uint(2));
        assert!(merged.conflicts().is_empty(), "a derived field drops the loser");
    }

    #[test]
    fn a_resolved_conflict_stays_resolved_when_the_other_side_did_not_touch_it() {
        let s = field::STACK;
        let mut ancestor = timed(&[(s, 2, 20)]);
        ancestor.set_conflicts(&BTreeMap::from([(s, vec![(Some(Value::Uint(1)), 10)])]));
        let resolved = timed(&[(s, 1, 30)]);
        let mut other = ancestor.clone();
        other.set_times(&BTreeMap::from([(s, 20)]));
        let merged = PhotoRecord { key: "k".into(), fields: merge_fields(Some(&ancestor), &other, &resolved).0 };
        assert_eq!(merged.fields[&s], Value::Uint(1));
        assert!(merged.conflicts().is_empty());
    }
}
