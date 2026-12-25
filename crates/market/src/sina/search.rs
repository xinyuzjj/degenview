//! Sina's symbol search: the same suggestion box Tencent's shares use (its `v_hint` is
//! JSON-unicode-escaped ASCII), answering the same mainland codes under this source.

use super::Sina;
use crate::error::ProviderError;
use crate::tencent::search::parse_hint;
use crate::tencent::wire::{encode, get_for};
use crate::venue::search::{Found, SearchResult, SymbolSearch};
use degenview_market_core::DataSource;

const SEARCH_URL: &str = "https://smartbox.gtimg.cn/s3/?t=all&q=";

impl SymbolSearch for Sina {
    fn search_tickers(&self, query: &str) -> Result<Found, ProviderError> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(Found::none());
        }
        let url = format!("{SEARCH_URL}{}", encode(query));
        let text: String = get_for(
            self.http.as_ref(),
            DataSource::Sina,
            &url,
            &crate::tencent::wire::HEADERS,
        )?;
        let hits: Vec<SearchResult> = parse_hint(&text, DataSource::Sina);
        Ok(Found::answered(hits))
    }
}
