//! Tencent (腾讯): the mainland's listed shares and indices, with no key. Candles come from
//! the chart APIs (`klines`: minute bars from `mkline`, daily bars from `fqkline` with the
//! front-adjusted series), search from the suggestion box (`search`), and watchlist prices from
//! the batch quote endpoint (`quotes`). Bars are cut on the Beijing clock (`Grid::Zoned`): the
//! lunch break holds no bars, and holidays are not modeled — the same simplifications the other
//! zoned listings make.

mod klines;
mod quotes;
pub(crate) mod search;
pub(crate) mod wire;

use super::ports::clock::Clock;
use super::ports::context::MarketContext;
use super::ports::http::{Http, Pace};
use super::venue::Venue;
use super::venue::candles::Candles;
use super::venue::info::{Caching, OlderPages, VenueInfo};
use super::venue::quotes::QuoteSource;
use super::venue::search::SymbolSearch;
use degenview_market_core::DataSource;
use std::sync::Arc;
use std::time::Duration;

pub struct Tencent {
    http: Arc<dyn Http>,
    clock: Arc<dyn Clock>,
}

impl Tencent {
    pub fn new(context: &MarketContext) -> Self {
        Self {
            http: context.http.clone(),
            clock: context.clock.clone(),
        }
    }
}

static INFO: VenueInfo = VenueInfo {
    id: DataSource::Tencent,
    caching: Caching::Always(Duration::ZERO),
    older_pages: OlderPages::Reuse,
    pace: Some(Pace::Tencent),
};

impl Venue for Tencent {
    fn info(&self) -> &'static VenueInfo {
        &INFO
    }

    fn candles(&self) -> Candles<'_> {
        Candles::Ranged(self)
    }

    fn search(&self) -> &dyn SymbolSearch {
        self
    }

    fn quotes(&self) -> Option<&dyn QuoteSource> {
        Some(self)
    }
}
