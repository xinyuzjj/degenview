//! Tencent writes a market as its exchange and code joined (`sh600519`, `sz000001`, `bj430047`),
//! and an index the same way (`sh000001`). The id is kept lower case, trimmed.

use super::SymbolGrammar;

/// The mainland indices Tencent carries: the headline boards, the STAR 50, the BSE 50 and the
/// CSI boards. They trade in points, not yuan.
pub const INDICES: [&str; 10] = [
    "sh000001", "sh000016", "sh000300", "sh000688", "sh000905", "sz399001", "sz399005",
    "sz399006", "sz399300", "bj899050",
];

/// Whether `id` names one of the indices.
pub fn is_index(id: &str) -> bool {
    let id = id.trim().to_ascii_lowercase();
    INDICES.contains(&id.as_str())
}

/// Whether `id` is one of the exchanges' share codes: `sh`, `sz` or `bj` and six digits. Anything
/// else Tencent's source carries is a futures contract (`rb0`, `au0`).
pub fn is_stock_code(id: &str) -> bool {
    let id = id.trim().to_ascii_lowercase();
    id.len() == 8
        && (id.starts_with("sh") || id.starts_with("sz") || id.starts_with("bj"))
        && id[2..].chars().all(|c| c.is_ascii_digit())
}

pub struct Grammar;

impl SymbolGrammar for Grammar {
    fn id(&self, symbol: &str) -> String {
        symbol.trim().to_ascii_lowercase()
    }

    fn display(&self, symbol: &str) -> String {
        symbol.trim().to_ascii_lowercase()
    }
}
