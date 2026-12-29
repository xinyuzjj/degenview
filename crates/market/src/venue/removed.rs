//! The two prediction-market providers this fork removed. Their [`DataSource`] ids stay, so
//! saved layouts and watchlist rows naming one still deserialise; asking the venue for anything
//! answers a plain refusal instead of reaching a provider.

use super::Venue;
use super::candles::{Candles, NewestCandles};
use super::info::{Caching, OlderPages, VenueInfo};
use super::search::{Found, SymbolSearch};
use crate::error::{ErrorKind, ProviderError};
use degenview_market_core::{DataSource, Kline, Timeframe, VenueSymbol};

static POLYMARKET_INFO: VenueInfo = VenueInfo {
    id: DataSource::Polymarket,
    caching: Caching::Never,
    older_pages: OlderPages::Refetch,
    pace: None,
};
static KALSHI_INFO: VenueInfo = VenueInfo {
    id: DataSource::Kalshi,
    caching: Caching::Never,
    older_pages: OlderPages::Refetch,
    pace: None,
};

pub(crate) struct Removed {
    info: &'static VenueInfo,
}

impl Removed {
    pub(crate) const POLYMARKET: Self = Self {
        info: &POLYMARKET_INFO,
    };
    pub(crate) const KALSHI: Self = Self { info: &KALSHI_INFO };

    fn refused(&self) -> ProviderError {
        ProviderError::new(
            self.info.id,
            ErrorKind::Refused(Some("该数据源（预测市场）已移除此分支".to_owned())),
        )
    }
}

impl Venue for Removed {
    fn info(&self) -> &'static VenueInfo {
        self.info
    }

    fn candles(&self) -> Candles<'_> {
        Candles::Newest(self)
    }

    fn search(&self) -> &dyn SymbolSearch {
        self
    }
}

impl NewestCandles for Removed {
    fn fetch_newest(
        &self,
        _symbol: &VenueSymbol,
        _timeframe: Timeframe,
        _count: usize,
    ) -> Result<Vec<Kline>, ProviderError> {
        Err(self.refused())
    }
}

impl SymbolSearch for Removed {
    fn search_tickers(&self, _query: &str) -> Result<Found, ProviderError> {
        Err(self.refused())
    }
}
