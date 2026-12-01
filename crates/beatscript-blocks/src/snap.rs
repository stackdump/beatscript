//! Snapping, decided by the grammar: a slot typed by nonterminal `X` takes a piece that stands for `Y` iff `X` derives `Y`
//! through the unit derivations of grammar.ebnf (src/generated.rs, `UNIT_EDGES`). The snap preview and the drop both ask
//! [`accepts`]; nothing else decides.

use crate::generated::{PieceKind, UNIT_EDGES};
use std::collections::BTreeSet;
use std::sync::OnceLock;

/// Does `slot` derive `nt` (reflexively, through unit derivations)?
pub fn derives(slot: &str, nt: &str) -> bool {
    if slot == nt {
        return true;
    }
    closure(slot).contains(nt)
}

fn closure(slot: &str) -> &'static BTreeSet<&'static str> {
    static ALL: OnceLock<Vec<(&'static str, BTreeSet<&'static str>)>> = OnceLock::new();
    let all = ALL.get_or_init(|| {
        UNIT_EDGES
            .iter()
            .map(|(x, _)| {
                let mut seen: BTreeSet<&'static str> = BTreeSet::new();
                let mut todo: Vec<&'static str> = vec![x];
                while let Some(n) = todo.pop() {
                    if let Some((_, ys)) = UNIT_EDGES.iter().find(|(a, _)| *a == n) {
                        for y in ys.iter() {
                            if seen.insert(y) {
                                todo.push(y);
                            }
                        }
                    }
                }
                (*x, seen)
            })
            .collect()
    });
    static EMPTY: OnceLock<BTreeSet<&'static str>> = OnceLock::new();
    all.iter().find(|(x, _)| *x == slot).map(|(_, s)| s).unwrap_or_else(|| EMPTY.get_or_init(BTreeSet::new))
}

/// Is `slot` a statement slot (a block's body, the top level)?
pub fn is_statement_slot(slot: &str) -> bool {
    derives(slot, "statement")
}

/// May a piece of `kind`, standing for `nt`, go in a slot typed `slot`? A comment or a raw statement goes in any statement
/// slot; anything else goes where the grammar derives it.
pub fn accepts(slot: &str, kind: PieceKind, nt: &str) -> bool {
    match kind {
        PieceKind::Comment | PieceKind::Raw => is_statement_slot(slot) && (nt == "statement" || derives(slot, nt) || derives("statement", nt)),
        PieceKind::Header => false,
        _ => !nt.is_empty() && derives(slot, nt),
    }
}
