//! Sina Finance (新浪财经): mainland A-share daily bars at raw (unadjusted) prices, with no key.
//! `CN_MarketData.getKLineData` answers the newest `datalen` days in one call (about 6,000 rows
//! measured 2026-12-25), so long history needs no paging. Minute bars and quotes are not offered.

mod klines;
mod search;

use super::ports::clock::Clock;
use super::ports::context::MarketContext;
use super::ports::http::{Http, Pace};
use super::venue::Venue;
use super::venue::candles::Candles;
use super::venue::info::{Caching, OlderPages, VenueInfo};
use super::venue::search::SymbolSearch;
use degenview_market_core::DataSource;
use std::sync::Arc;
use std::time::Duration;

pub struct Sina {
    pub(super) http: Arc<dyn Http>,
    pub(super) clock: Arc<dyn Clock>,
}

impl Sina {
    pub fn new(context: &MarketContext) -> Self {
        Self {
            http: context.http.clone(),
            clock: context.clock.clone(),
        }
    }
}

static INFO: VenueInfo = VenueInfo {
    id: DataSource::Sina,
    caching: Caching::Always(Duration::ZERO),
    older_pages: OlderPages::Reuse,
    pace: Some(Pace::Sina),
};

impl Venue for Sina {
    fn info(&self) -> &'static VenueInfo {
        &INFO
    }

    fn candles(&self) -> Candles<'_> {
        Candles::Ranged(self)
    }

    fn search(&self) -> &dyn SymbolSearch {
        self
    }
}
