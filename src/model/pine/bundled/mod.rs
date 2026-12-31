//! The Pine indicators that ship inside the app (`indicators/*.pine`). Unlike the demo scripts
//! they are never copied into the user's library: they are always available, offered by the
//! add-indicator picker and the chart's "+" menu, and applied to a chart as a Pine instance whose
//! script id is [`script_id`]. Every one is original work from the published definition of the
//! study, under the app's own license.

use crate::i18n::{Marked, tr_noop};
use crate::model::indicators::catalog::Family;

/// One bundled indicator: its catalog text and its Pine source.
#[derive(Debug, PartialEq)]
pub struct BundledIndicator {
    /// Stable, used for favorites and the instance's script id. Never reuse or rename one.
    pub id: &'static str,
    pub name: Marked,
    pub family: Family,
    pub summary: Marked,
    pub description: Marked,
    /// Other names a search matches.
    pub aliases: &'static [&'static str],
    /// On the price pane (`true`) or in a pane of its own.
    pub overlay: bool,
    pub author: &'static str,
    pub license: &'static str,
    /// TradingView's own cover image, when the script came from TradingView.
    pub thumbnail: Option<&'static [u8]>,
    pub source: &'static str,
}

/// The indicator that draws one symbol in a pane of its own, and the name of its symbol input.
pub const SYMBOL_PANE: &str = "symbol-pane";
pub const SYMBOL_PANE_INPUT: &str = "sym";

/// The prefix of a bundled indicator's script id on a chart.
pub const SCRIPT_ID_PREFIX: &str = "builtin:";

/// The script id a chart instance of `indicator` carries.
pub fn script_id(indicator: &BundledIndicator) -> String {
    format!("{SCRIPT_ID_PREFIX}{}", indicator.id)
}

pub fn find(id: &str) -> Option<&'static BundledIndicator> {
    ALL.iter().find(|indicator| indicator.id == id)
}

macro_rules! indicator {
    (
        $id:literal, $name:expr, $family:ident, $overlay:literal,
        $summary:expr, $description:expr, [$($alias:literal),* $(,)?]
    ) => {
        BundledIndicator {
            id: $id,
            name: $name,
            family: Family::$family,
            summary: $summary,
            description: $description,
            aliases: &[$($alias),*],
            overlay: $overlay,
            author: "DegenView",
            license: "GPL-3.0-only",
            thumbnail: None,
            source: include_str!(concat!($id, ".pine")),
        }
    };
}

/// A third-party bundled script: the source is kept byte-for-byte, with its author and licence.
macro_rules! tv {
    (
        $id:literal, $name:expr, $family:ident, $overlay:literal,
        $author:literal, $license:literal, $summary:expr, $description:expr,
        [$($alias:literal),* $(,)?]
    ) => {
        BundledIndicator {
            id: $id,
            name: $name,
            family: Family::$family,
            summary: $summary,
            description: $description,
            aliases: &[$($alias),*],
            overlay: $overlay,
            author: $author,
            license: $license,
            thumbnail: Some(include_bytes!(concat!(
                "../../../../assets/tv-popular/",
                $id,
                ".jpg"
            ))),
            source: include_str!(concat!($id, ".pine")),
        }
    };
}

/// Every bundled indicator: overlays first, then the ones with a pane of their own.
pub static ALL: [BundledIndicator; 81] = [
    indicator!(
        "ichimoku-cloud",
        tr_noop!("Ichimoku Cloud"),
        Trend,
        true,
        tr_noop!("Midline averages and a projected cloud that frames the trend."),
        tr_noop!(
            "Ichimoku Kinko Hyo draws a conversion and a base line and a cloud between two leading spans shifted forward. Price above the cloud is bullish, below is bearish, inside is indecision. The lagging span is the close, drawn back by the same distance."
        ),
        ["ichimoku kinko hyo", "kumo", "tenkan", "kijun"]
    ),
    indicator!(
        "parabolic-sar",
        tr_noop!("Parabolic SAR"),
        Trend,
        true,
        tr_noop!("A trailing stop that accelerates toward price."),
        tr_noop!(
            "Wilder's Parabolic Stop and Reverse puts a dot below the bars while the trend is up and above them while it is down, speeding up as the trend runs. A dot that flips side is a reversal signal."
        ),
        ["psar", "stop and reverse", "sar"]
    ),
    indicator!(
        "donchian-channels",
        tr_noop!("Donchian Channels"),
        Volatility,
        true,
        tr_noop!("The highest high and lowest low of the last N bars."),
        tr_noop!(
            "Draws the highest high and lowest low over a window with their midpoint. A close beyond a band is a breakout, which is the entry rule of the classic turtle system."
        ),
        ["donchian", "turtle", "price channel"]
    ),
    indicator!(
        "keltner-channels",
        tr_noop!("Keltner Channels"),
        Volatility,
        true,
        tr_noop!("An EMA with bands a multiple of the ATR away."),
        tr_noop!(
            "A moving average with bands set by the Average True Range, so the channel follows volatility. Closes outside the channel suggest a strong move; a flat, narrow channel suggests a range."
        ),
        ["keltner", "kc", "atr bands"]
    ),
    indicator!(
        "vwap",
        tr_noop!("VWAP"),
        VolumeFlow,
        true,
        tr_noop!("Volume weighted average price, restarted each day, with bands."),
        tr_noop!(
            "The average price weighted by volume since the start of the day, with bands a multiple of the volume-weighted standard deviation away. Traders use it as the fair price of the session. It needs volume."
        ),
        ["volume weighted average price", "anchored vwap"]
    ),
    indicator!(
        "moving-average-ribbon",
        tr_noop!("Moving Average Ribbon"),
        Trend,
        true,
        tr_noop!("Six moving averages of increasing length."),
        tr_noop!(
            "Six averages (SMA, EMA, WMA or HMA) from a first length in equal steps. A fanned-out ribbon means a strong trend, a tangle means a range, and the order of the lines flips when the trend does."
        ),
        ["ma ribbon", "ema ribbon", "guppy"]
    ),
    indicator!(
        "williams-fractals",
        tr_noop!("Williams Fractals"),
        Structure,
        true,
        tr_noop!("Marks swing highs and lows confirmed by the bars on each side."),
        tr_noop!(
            "A fractal is a bar whose high (or low) is the highest (lowest) of the bars either side of it. Each is confirmed after those bars close, and the mark is placed back on the bar. Fractals are often used as support, resistance and stop levels."
        ),
        ["fractal", "swing high", "swing low", "pivot"]
    ),
    indicator!(
        "linear-regression-bands",
        tr_noop!("Linear Regression Bands"),
        Trend,
        true,
        tr_noop!("The least-squares line of recent closes with deviation bands."),
        tr_noop!(
            "Fits a straight line through the last N closes and draws bands a multiple of the standard deviation above and below it. The slope is the trend and the bands show how stretched price is from it."
        ),
        ["linreg", "regression channel", "least squares"]
    ),
    indicator!(
        "macd",
        tr_noop!("MACD"),
        Momentum,
        false,
        tr_noop!("Moving Average Convergence Divergence with signal and histogram."),
        tr_noop!(
            "The difference between a fast and a slow EMA, a signal line of that difference, and a histogram of the gap. The histogram is darker while momentum is growing. A MACD line crossing its signal is the classic trigger."
        ),
        ["moving average convergence divergence"]
    ),
    indicator!(
        "rsi",
        tr_noop!("RSI"),
        Momentum,
        false,
        tr_noop!("Relative Strength Index, 14 periods, 0 to 100."),
        tr_noop!(
            "Wilder's momentum oscillator: the average gain over the average loss across the last N bars, scaled from 0 to 100. Above the upper level is conventionally overbought and below the lower level oversold."
        ),
        ["relative strength index", "rsi 14"]
    ),
    indicator!(
        "stochastic",
        tr_noop!("Stochastic"),
        Momentum,
        false,
        tr_noop!("Where the close sits inside the recent range, 0 to 100."),
        tr_noop!(
            "Compares the close with the high-low range of the last N bars, smoothed into %K and %D. Above the upper level is overbought and below the lower level is oversold."
        ),
        ["stoch", "stochastic oscillator", "%k", "%d"]
    ),
    indicator!(
        "stochastic-rsi",
        tr_noop!("Stochastic RSI"),
        Momentum,
        false,
        tr_noop!("The Stochastic formula applied to RSI."),
        tr_noop!(
            "Applies the Stochastic to the RSI instead of price. It reaches the ends of its range far more often than RSI itself, so it times turns earlier and gives more false ones."
        ),
        ["stoch rsi", "stochrsi"]
    ),
    indicator!(
        "cci",
        tr_noop!("CCI"),
        Momentum,
        false,
        tr_noop!("Commodity Channel Index: distance from the average price."),
        tr_noop!(
            "Measures how far the typical price is from its moving average in units of the mean deviation. Readings beyond +100 or -100 mark an unusually strong move."
        ),
        ["commodity channel index"]
    ),
    indicator!(
        "williams-r",
        tr_noop!("Williams %R"),
        Momentum,
        false,
        tr_noop!("Distance of the close below the recent high, 0 to -100."),
        tr_noop!(
            "Shows where the close is relative to the highest high of the last N bars. Above -20 is overbought and below -80 is oversold. It is the Stochastic turned upside down."
        ),
        ["williams percent r", "wpr", "%r"]
    ),
    indicator!(
        "adx-dmi",
        tr_noop!("ADX / DMI"),
        Trend,
        false,
        tr_noop!("Trend strength (ADX) with the +DI and -DI direction lines."),
        tr_noop!(
            "ADX measures how strong a trend is, not which way: above about 25 there is a trend. +DI over -DI means the trend is up, the reverse that it is down."
        ),
        [
            "adx",
            "dmi",
            "directional movement index",
            "average directional index"
        ]
    ),
    indicator!(
        "aroon",
        tr_noop!("Aroon"),
        Trend,
        false,
        tr_noop!("How recently the highest high and lowest low happened."),
        tr_noop!(
            "Aroon Up and Aroon Down, each 0 to 100, say how many bars ago the highest high and the lowest low were. A strong Aroon Up with a weak Aroon Down is an uptrend."
        ),
        ["aroon up", "aroon down", "aroon oscillator"]
    ),
    indicator!(
        "atr",
        tr_noop!("ATR"),
        Volatility,
        false,
        tr_noop!("Average True Range: the typical bar size including gaps."),
        tr_noop!(
            "Wilder's Average True Range, in price units or as a percent of the close. It measures volatility, not direction, and is widely used to size stops and positions."
        ),
        ["average true range", "true range"]
    ),
    indicator!(
        "obv",
        tr_noop!("OBV"),
        VolumeFlow,
        false,
        tr_noop!("On-Balance Volume: a running total of signed volume."),
        tr_noop!(
            "Adds the bar's volume on an up close and subtracts it on a down close, with a moving average of the total as its signal. Rising OBV while price is flat suggests accumulation."
        ),
        ["on balance volume"]
    ),
    indicator!(
        "money-flow-index",
        tr_noop!("Money Flow Index"),
        VolumeFlow,
        false,
        tr_noop!("A volume-weighted RSI, 0 to 100."),
        tr_noop!(
            "Like RSI but built from the typical price times volume. Above 80 is overbought and below 20 oversold; a new price extreme that MFI does not confirm is a divergence. It needs volume."
        ),
        ["mfi", "volume rsi"]
    ),
    indicator!(
        "chaikin-money-flow",
        tr_noop!("Chaikin Money Flow"),
        VolumeFlow,
        false,
        tr_noop!("Buying and selling pressure over N bars, -1 to +1."),
        tr_noop!(
            "Weights each bar's volume by where it closed inside its range and sums over N bars. Above zero means closes lean toward the highs (buying pressure). It needs volume."
        ),
        ["cmf", "chaikin"]
    ),
    indicator!(
        "awesome-oscillator",
        tr_noop!("Awesome Oscillator"),
        Momentum,
        false,
        tr_noop!("Fast minus slow average of the bar midpoint."),
        tr_noop!(
            "Bill Williams' histogram: a 5-period average of the midpoint minus a 34-period one. Green bars are rising and red bars falling; crossing zero is a momentum shift."
        ),
        ["ao", "bill williams"]
    ),
    indicator!(
        "symbol-pane",
        tr_noop!("Symbol in a Pane"),
        Structure,
        false,
        tr_noop!("Another market or your own series, below the chart with its own scale."),
        tr_noop!(
            "Draws one symbol in a pane of its own: a market from any source or one of your own data series. A value appears on the bar it was known on and stands until the next one."
        ),
        [
            "compare",
            "spread",
            "custom data",
            "another symbol",
            "own pane"
        ]
    ),
    tv!(
        "tv-vfopxwdhdphorvjyrtcuhoyeqpocrr45",
        tr_noop!("SuperTrend"),
        Trend,
        true,
        "KivancOzbilgic",
        "Unspecified (open-source TV script)",
        tr_noop!("TradingView open-source script by KivancOzbilgic."),
        tr_noop!("TradingView open-source indicator by KivancOzbilgic (78,925 boosts). Original source and licence header retained. https://www.tradingview.com/script/r6dAP7yi/"),
        []
    ),
    tv!(
        "tv-nxs6soodr880hrvh9va36ucajc14bokc",
        tr_noop!("Support and Resistance Levels with Breaks [LuxAlgo]"),
        Structure,
        true,
        "LuxAlgo",
        "CC BY-NC-SA 4.0",
        tr_noop!("TradingView open-source script by LuxAlgo."),
        tr_noop!("TradingView open-source indicator by LuxAlgo (61,212 boosts). Original source and licence header retained. https://www.tradingview.com/script/JDFoWQbL/"),
        []
    ),
    tv!(
        "tv-1a32fae03299466690dcdde76d812c78",
        tr_noop!("Trendlines with Breaks [LuxAlgo]"),
        Structure,
        true,
        "LuxAlgo",
        "CC BY-NC-SA 4.0",
        tr_noop!("TradingView open-source script by LuxAlgo."),
        tr_noop!("TradingView open-source indicator by LuxAlgo (50,272 boosts). Original source and licence header retained. https://www.tradingview.com/script/IYL88A1N/"),
        []
    ),
    tv!(
        "tv-932",
        tr_noop!("ADX and DI"),
        Trend,
        false,
        "BeikabuOyaji",
        "MPL-2.0",
        tr_noop!("TradingView open-source script by BeikabuOyaji."),
        tr_noop!("TradingView open-source indicator by BeikabuOyaji (44,933 boosts). Original source and licence header retained. https://www.tradingview.com/script/VTPMMOrx/"),
        []
    ),
    tv!(
        "tv-ad25fb10941f48b5bc2a44a6784040c6",
        tr_noop!("Support and Resistance (High Volume Boxes) [ChartPrime]"),
        VolumeFlow,
        true,
        "ChartPrime",
        "MPL-2.0",
        tr_noop!("TradingView open-source script by ChartPrime."),
        tr_noop!("TradingView open-source indicator by ChartPrime (41,061 boosts). Original source and licence header retained. https://www.tradingview.com/script/Uz2AJ0i4/"),
        []
    ),
    tv!(
        "tv-0b06925f650940fba1d8d7c0d8e484dd",
        tr_noop!("Sessions [LuxAlgo]"),
        Structure,
        true,
        "LuxAlgo",
        "CC BY-NC-SA 4.0",
        tr_noop!("TradingView open-source script by LuxAlgo."),
        tr_noop!("TradingView open-source indicator by LuxAlgo (38,393 boosts). Original source and licence header retained. https://www.tradingview.com/script/bkb6vZDz/"),
        []
    ),
    tv!(
        "tv-fvsb3j0i87lvtzpkrqty5hduedsgdnm6",
        tr_noop!("Order Block Finder (Experimental)"),
        Structure,
        true,
        "wugamlo",
        "MPL-2.0",
        tr_noop!("TradingView open-source script by wugamlo."),
        tr_noop!("TradingView open-source indicator by wugamlo (38,080 boosts). Original source and licence header retained. https://www.tradingview.com/script/R8g2YHdg/"),
        []
    ),
    tv!(
        "tv-7c893384ebc34d83b9f1ec3275e2f002",
        tr_noop!("Order Block Detector [LuxAlgo]"),
        Structure,
        true,
        "LuxAlgo",
        "CC BY-NC-SA 4.0",
        tr_noop!("TradingView open-source script by LuxAlgo."),
        tr_noop!("TradingView open-source indicator by LuxAlgo (37,270 boosts). Original source and licence header retained. https://www.tradingview.com/script/KvGhxGxY/"),
        []
    ),
    tv!(
        "tv-fbdefadd24d14a49a1f1e16a042fb2e7",
        tr_noop!("TMA Overlay"),
        Trend,
        true,
        "ArtyFXC",
        "Unspecified (open-source TV script)",
        tr_noop!("TradingView open-source script by ArtyFXC."),
        tr_noop!("TradingView open-source indicator by ArtyFXC (36,988 boosts). Original source and licence header retained. https://www.tradingview.com/script/zX3fvduH/"),
        []
    ),
    tv!(
        "tv-6d9015a1d65f4b53acaa7210554c446b",
        tr_noop!("Nadaraya-Watson Envelope [LuxAlgo]"),
        Trend,
        true,
        "LuxAlgo",
        "CC BY-NC-SA 4.0",
        tr_noop!("TradingView open-source script by LuxAlgo."),
        tr_noop!("TradingView open-source indicator by LuxAlgo (33,631 boosts). Original source and licence header retained. https://www.tradingview.com/script/Iko0E2kL/"),
        []
    ),
    tv!(
        "tv-5xi4dbweuiqru0fx6zkii2oddviw9q2j",
        tr_noop!("Divergence for Many Indicators v4"),
        Momentum,
        true,
        "LonesomeTheBlue",
        "MPL-2.0",
        tr_noop!("TradingView open-source script by LonesomeTheBlue."),
        tr_noop!("TradingView open-source indicator by LonesomeTheBlue (29,675 boosts). Original source and licence header retained. https://www.tradingview.com/script/n8AGnIZd/"),
        []
    ),
    tv!(
        "tv-8f7cafcbf049442c913d0eadb3531263",
        tr_noop!("SuperTrend AI (Clustering) [LuxAlgo]"),
        Trend,
        true,
        "LuxAlgo",
        "CC BY-NC-SA 4.0",
        tr_noop!("TradingView open-source script by LuxAlgo."),
        tr_noop!("TradingView open-source indicator by LuxAlgo (28,771 boosts). Original source and licence header retained. https://www.tradingview.com/script/wP7WWjLL/"),
        []
    ),
    tv!(
        "tv-hn4w1enw3b9hp5osa2mnmihmyuqlphut",
        tr_noop!("Pivot Point Supertrend"),
        Structure,
        true,
        "LonesomeTheBlue",
        "MPL-2.0",
        tr_noop!("TradingView open-source script by LonesomeTheBlue."),
        tr_noop!("TradingView open-source indicator by LonesomeTheBlue (28,710 boosts). Original source and licence header retained. https://www.tradingview.com/script/L0AIiLvH/"),
        []
    ),
    tv!(
        "tv-a6b9fdb570244e3db61b0e74ddbba94f",
        tr_noop!("AlphaTrend"),
        Volatility,
        true,
        "KivancOzbilgic",
        "MPL-2.0",
        tr_noop!("TradingView open-source script by KivancOzbilgic."),
        tr_noop!("TradingView open-source indicator by KivancOzbilgic (28,179 boosts). Original source and licence header retained. https://www.tradingview.com/script/o50NYLAZ/"),
        []
    ),
    tv!(
        "tv-1025",
        tr_noop!("Madrid Moving Average Ribbon"),
        Trend,
        true,
        "Madrid",
        "Unspecified (open-source TV script)",
        tr_noop!("TradingView open-source script by Madrid."),
        tr_noop!("TradingView open-source indicator by Madrid (28,161 boosts). Original source and licence header retained. https://www.tradingview.com/script/1JKqmEKy/"),
        []
    ),
    tv!(
        "tv-0f06a7f8e33f4596aa09f01e1bd44324",
        tr_noop!("Super OrderBlock / FVG / BoS Tools by makuchaku & eFe"),
        Structure,
        true,
        "makuchaku",
        "MPL-2.0",
        tr_noop!("TradingView open-source script by makuchaku."),
        tr_noop!("TradingView open-source indicator by makuchaku (27,442 boosts). Original source and licence header retained. https://www.tradingview.com/script/aZACDmTC/"),
        []
    ),
    tv!(
        "tv-ff639e15f24646fbaf19ae22ac663140",
        tr_noop!("Fair Value Gap [LuxAlgo]"),
        Structure,
        true,
        "LuxAlgo",
        "CC BY-NC-SA 4.0",
        tr_noop!("TradingView open-source script by LuxAlgo."),
        tr_noop!("TradingView open-source indicator by LuxAlgo (24,363 boosts). Original source and licence header retained. https://www.tradingview.com/script/jWY4Uiez/"),
        []
    ),
    tv!(
        "tv-ua35geckota2efgi63sd2wcsmca4njxp",
        tr_noop!("VuManChu Cipher B + Divergences"),
        Momentum,
        false,
        "vumanchu",
        "Unspecified (open-source TV script)",
        tr_noop!("TradingView open-source script by vumanchu."),
        tr_noop!("TradingView open-source indicator by vumanchu (24,179 boosts). Original source and licence header retained. https://www.tradingview.com/script/Msm4SjwI/"),
        []
    ),
    tv!(
        "tv-e41b7abd03224b3fb9cf6394c0846ec1",
        tr_noop!("Price Action Smart Money Concepts [BigBeluga]"),
        Trend,
        true,
        "BigBeluga",
        "MPL-2.0",
        tr_noop!("TradingView open-source script by BigBeluga."),
        tr_noop!("TradingView open-source indicator by BigBeluga (23,846 boosts). Original source and licence header retained. https://www.tradingview.com/script/jvNJYfbL/"),
        []
    ),
    tv!(
        "tv-tamed007brbj7g7qbamngynd1cgusk5b",
        tr_noop!("Hull Suite"),
        Trend,
        true,
        "InSilico",
        "Unspecified (open-source TV script)",
        tr_noop!("TradingView open-source script by InSilico."),
        tr_noop!("TradingView open-source indicator by InSilico (21,794 boosts). Original source and licence header retained. https://www.tradingview.com/script/hg92pFwS/"),
        []
    ),
    tv!(
        "tv-nbolc1ujikuxr1gvpdezorpeqihy7fpu",
        tr_noop!("Optimized Trend Tracker"),
        Trend,
        true,
        "KivancOzbilgic",
        "MPL-2.0",
        tr_noop!("TradingView open-source script by KivancOzbilgic."),
        tr_noop!("TradingView open-source indicator by KivancOzbilgic (21,463 boosts). Original source and licence header retained. https://www.tradingview.com/script/zVhoDQME/"),
        []
    ),
    tv!(
        "tv-xnu5rte4hzzxp4s1anv1lics5cnfgpqj",
        tr_noop!("Scalping PullBack Tool R1 by JustUncleL"),
        Trend,
        true,
        "JustUncleL",
        "Unspecified (open-source TV script)",
        tr_noop!("TradingView open-source script by JustUncleL."),
        tr_noop!("TradingView open-source indicator by JustUncleL (21,356 boosts). Original source and licence header retained. https://www.tradingview.com/script/n1co3drh/"),
        []
    ),
    tv!(
        "tv-tfpvvpsmejv84zm8whibqvcz79v6bec8",
        tr_noop!("Volume Profile Free Ultra SLI (100 Levels Value Area VWAP) - RRB"),
        VolumeFlow,
        true,
        "RagingRocketBull",
        "Unspecified (open-source TV script)",
        tr_noop!("TradingView open-source script by RagingRocketBull."),
        tr_noop!("TradingView open-source indicator by RagingRocketBull (20,379 boosts). Original source and licence header retained. https://www.tradingview.com/script/W5N54CeR/"),
        []
    ),
    tv!(
        "tv-bjjwszt5xjkcb1dsftn3hxqfdb4seoau",
        tr_noop!("Turtle Trade Channels Indicator TUTCI"),
        Structure,
        true,
        "KivancOzbilgic",
        "Unspecified (open-source TV script)",
        tr_noop!("TradingView open-source script by KivancOzbilgic."),
        tr_noop!("TradingView open-source indicator by KivancOzbilgic (19,599 boosts). Original source and licence header retained. https://www.tradingview.com/script/pB5nv16J/"),
        []
    ),
    tv!(
        "tv-ps6kwkowqljpzhvtaj2ordyjn1ewe9ga",
        tr_noop!("Profit Maximizer PMax"),
        Trend,
        true,
        "KivancOzbilgic",
        "MPL-2.0",
        tr_noop!("TradingView open-source script by KivancOzbilgic."),
        tr_noop!("TradingView open-source indicator by KivancOzbilgic (19,305 boosts). Original source and licence header retained. https://www.tradingview.com/script/sU9molfV/"),
        []
    ),
    tv!(
        "tv-3d8b91f226af41dfa36df2db1c21ae80",
        tr_noop!("Volume Profile, Pivot Anchored by DGT"),
        VolumeFlow,
        false,
        "dgtrd",
        "Unspecified (open-source TV script)",
        tr_noop!("TradingView open-source script by dgtrd."),
        tr_noop!("TradingView open-source indicator by dgtrd (18,479 boosts). Original source and licence header retained. https://www.tradingview.com/script/utCRHZeP/"),
        []
    ),
    tv!(
        "tv-f9af35aecc5d410a8c5eced2aa5417df",
        tr_noop!("CM MACD Custom Indicator - Multiple Time Frame - V2"),
        Momentum,
        false,
        "ChrisMoody",
        "Unspecified (open-source TV script)",
        tr_noop!("TradingView open-source script by ChrisMoody."),
        tr_noop!("TradingView open-source indicator by ChrisMoody (17,807 boosts). Original source and licence header retained. https://www.tradingview.com/script/XFr7xHqZ/"),
        []
    ),
    tv!(
        "tv-a16471dc85414264a69ccb4121308b9c",
        tr_noop!("Smart Money Structure | GainzAlgo"),
        Structure,
        true,
        "GainzAlgo",
        "Unspecified (open-source TV script)",
        tr_noop!("TradingView open-source script by GainzAlgo."),
        tr_noop!("TradingView open-source indicator by GainzAlgo (17,657 boosts). Original source and licence header retained. https://www.tradingview.com/script/HKBMUhq3/"),
        []
    ),
    tv!(
        "tv-b1702429dc1f4ab0a2cbdf51fd796448",
        tr_noop!("Volume Delta Candles [LuxAlgo]"),
        VolumeFlow,
        true,
        "LuxAlgo",
        "CC BY-NC-SA 4.0",
        tr_noop!("TradingView open-source script by LuxAlgo."),
        tr_noop!("TradingView open-source indicator by LuxAlgo (17,004 boosts). Original source and licence header retained. https://www.tradingview.com/script/BdlG9FNZ/"),
        []
    ),
    tv!(
        "tv-xqtks6hb2yxgpjzqmyob9or9q5vrekya",
        tr_noop!("Trend Direction Helper (ZigZag and S/R and HH/LL labels)"),
        Structure,
        true,
        "Daveatt",
        "Unspecified (open-source TV script)",
        tr_noop!("TradingView open-source script by Daveatt."),
        tr_noop!("TradingView open-source indicator by Daveatt (16,283 boosts). Original source and licence header retained. https://www.tradingview.com/script/prH14cfo/"),
        []
    ),
    tv!(
        "tv-7357271676064ac79e2d95a9608710cf",
        tr_noop!("Reversal Signals [LuxAlgo]"),
        Momentum,
        false,
        "LuxAlgo",
        "CC BY-NC-SA 4.0",
        tr_noop!("TradingView open-source script by LuxAlgo."),
        tr_noop!("TradingView open-source indicator by LuxAlgo (16,214 boosts). Original source and licence header retained. https://www.tradingview.com/script/qTWl7ZOy/"),
        []
    ),
    tv!(
        "tv-1505",
        tr_noop!("[RS]Support and Resistance V0"),
        Structure,
        false,
        "RicardoSantos",
        "MPL-2.0",
        tr_noop!("TradingView open-source script by RicardoSantos."),
        tr_noop!("TradingView open-source indicator by RicardoSantos (16,213 boosts). Original source and licence header retained. https://www.tradingview.com/script/JWdq2Bni/"),
        []
    ),
    tv!(
        "tv-zytqojqg7lttinposlfghuvp4be0tgdz",
        tr_noop!("SSL Hybrid"),
        Trend,
        true,
        "Mihkel00",
        "Unspecified (open-source TV script)",
        tr_noop!("TradingView open-source script by Mihkel00."),
        tr_noop!("TradingView open-source indicator by Mihkel00 (16,037 boosts). Original source and licence header retained. https://www.tradingview.com/script/C3MlAWCw/"),
        []
    ),
    tv!(
        "tv-r4mvrjtjdcvi3sda8ovxfyqjelap4dgq",
        tr_noop!("Elliot Wave Oscillator"),
        Momentum,
        false,
        "koryu",
        "Unspecified (open-source TV script)",
        tr_noop!("TradingView open-source script by koryu."),
        tr_noop!("TradingView open-source indicator by koryu (15,959 boosts). Original source and licence header retained. https://www.tradingview.com/script/VNJP71tP/"),
        []
    ),
    tv!(
        "tv-y0ns0nivtf16dgnb4tqlbqpyskdjgsbb",
        tr_noop!("Hash Ribbons"),
        Trend,
        false,
        "capriole_charles",
        "Unspecified (open-source TV script)",
        tr_noop!("TradingView open-source script by capriole_charles."),
        tr_noop!("TradingView open-source indicator by capriole_charles (15,764 boosts). Original source and licence header retained. https://www.tradingview.com/script/kT7jIvqv/"),
        []
    ),
    tv!(
        "tv-smogfr6p3nrifhgkakqbv9wwl8bfcuma",
        tr_noop!("Fibonacci Extension / Retracement / Pivot Points by DGT"),
        Structure,
        false,
        "dgtrd",
        "Unspecified (open-source TV script)",
        tr_noop!("TradingView open-source script by dgtrd."),
        tr_noop!("TradingView open-source indicator by dgtrd (15,743 boosts). Original source and licence header retained. https://www.tradingview.com/script/FWYQ4vTk/"),
        []
    ),
    tv!(
        "tv-d7eefaf9a1ea4811bb0cbc0c1d9a7334",
        tr_noop!("Zero Lag Trend Signals (MTF) [AlgoAlpha]"),
        Trend,
        true,
        "AlgoAlpha",
        "MPL-2.0",
        tr_noop!("TradingView open-source script by AlgoAlpha."),
        tr_noop!("TradingView open-source indicator by AlgoAlpha (15,663 boosts). Original source and licence header retained. https://www.tradingview.com/script/tHK4O1Fi/"),
        []
    ),
    tv!(
        "tv-b9cb7df16fe848cf86e443acb35b4a48",
        tr_noop!("Market Structure CHoCH/BOS (Fractal) [LuxAlgo]"),
        Structure,
        true,
        "LuxAlgo",
        "CC BY-NC-SA 4.0",
        tr_noop!("TradingView open-source script by LuxAlgo."),
        tr_noop!("TradingView open-source indicator by LuxAlgo (15,406 boosts). Original source and licence header retained. https://www.tradingview.com/script/ZpHqSrBK/"),
        []
    ),
    tv!(
        "tv-ecvfctflqpt475hg8qw7yya89nxmtsga",
        tr_noop!("VuManChu Swing Free"),
        Trend,
        true,
        "Jazal",
        "MPL-2.0",
        tr_noop!("TradingView open-source script by Jazal."),
        tr_noop!("TradingView open-source indicator by Jazal (15,388 boosts). Original source and licence header retained. https://www.tradingview.com/script/q23anHmP/"),
        []
    ),
    tv!(
        "tv-jnlzbfpydoa3zfhjxtusk3cd7dbsi4sk",
        tr_noop!("FXN - Asian Session Range"),
        Volatility,
        true,
        "RobMinty",
        "Unspecified (open-source TV script)",
        tr_noop!("TradingView open-source script by RobMinty."),
        tr_noop!("TradingView open-source indicator by RobMinty (15,148 boosts). Original source and licence header retained. https://www.tradingview.com/script/9o6kQF9j/"),
        []
    ),
    tv!(
        "tv-ckgsq3i4cytbggf4qcbx8hrxowpx8lub",
        tr_noop!("RSI cyclic smoothed v2"),
        Momentum,
        false,
        "StockMarketCycles",
        "CC BY-NC-SA 4.0",
        tr_noop!("TradingView open-source script by StockMarketCycles."),
        tr_noop!("TradingView open-source indicator by StockMarketCycles (15,116 boosts). Original source and licence header retained. https://www.tradingview.com/script/TmqiR1jp/"),
        []
    ),
    tv!(
        "tv-e0b0f14afbd340a9ba21c909382ded51",
        tr_noop!("ICT Unicorn Model [LuxAlgo]"),
        Structure,
        true,
        "LuxAlgo",
        "CC BY-NC-SA 4.0",
        tr_noop!("TradingView open-source script by LuxAlgo."),
        tr_noop!("TradingView open-source indicator by LuxAlgo (15,111 boosts). Original source and licence header retained. https://www.tradingview.com/script/1Qz7pb91/"),
        []
    ),
    tv!(
        "tv-0f80bcf05d544d4c98fde06faab1c976",
        tr_noop!("Self-Aware Trend System [WillyAlgoTrader]"),
        Trend,
        true,
        "WillyAlgoTrader",
        "Unspecified (open-source TV script)",
        tr_noop!("TradingView open-source script by WillyAlgoTrader."),
        tr_noop!("TradingView open-source indicator by WillyAlgoTrader (14,702 boosts). Original source and licence header retained. https://www.tradingview.com/script/sXFWVpmg/"),
        []
    ),
    tv!(
        "tv-fbe4ec4522ff4210b7940afba74e3264",
        tr_noop!("Range Detector [LuxAlgo]"),
        Volatility,
        true,
        "LuxAlgo",
        "CC BY-NC-SA 4.0",
        tr_noop!("TradingView open-source script by LuxAlgo."),
        tr_noop!("TradingView open-source indicator by LuxAlgo (14,571 boosts). Original source and licence header retained. https://www.tradingview.com/script/QOuZIuvH/"),
        []
    ),
    tv!(
        "tv-63089ae49dba4c1283a5171e015e2608",
        tr_noop!("ICT Silver Bullet [LuxAlgo]"),
        Structure,
        true,
        "LuxAlgo",
        "CC BY-NC-SA 4.0",
        tr_noop!("TradingView open-source script by LuxAlgo."),
        tr_noop!("TradingView open-source indicator by LuxAlgo (14,427 boosts). Original source and licence header retained. https://www.tradingview.com/script/fq4wSUev/"),
        []
    ),
    tv!(
        "tv-d8ac464cee1948a7a8ba67eaf8c01dc7",
        tr_noop!("Linear Regression Oscillator [ChartPrime]"),
        Momentum,
        false,
        "ChartPrime",
        "MPL-2.0",
        tr_noop!("TradingView open-source script by ChartPrime."),
        tr_noop!("TradingView open-source indicator by ChartPrime (14,258 boosts). Original source and licence header retained. https://www.tradingview.com/script/MyKmv8br/"),
        []
    ),
    tv!(
        "tv-d51310cecb9d406bbd144b864297c28a",
        tr_noop!("ORB Algo | Flux Charts"),
        Trend,
        true,
        "fluxchart",
        "MPL-2.0",
        tr_noop!("TradingView open-source script by fluxchart."),
        tr_noop!("TradingView open-source indicator by fluxchart (14,176 boosts). Original source and licence header retained. https://www.tradingview.com/script/UQxtKcrL/"),
        []
    ),
    tv!(
        "tv-wdtgktfs2ef2dolptww5ch4wyzonlmq5",
        tr_noop!("Ripster EMA Clouds"),
        Trend,
        true,
        "ripster47",
        "MPL-2.0",
        tr_noop!("TradingView open-source script by ripster47."),
        tr_noop!("TradingView open-source indicator by ripster47 (13,696 boosts). Original source and licence header retained. https://www.tradingview.com/script/7LPOiiMN/"),
        []
    ),
    tv!(
        "tv-dekjq3opwnpu7edqkxati5zjexmcxrol",
        tr_noop!("TV Community Algo"),
        Trend,
        true,
        "HomelessLemon",
        "CC BY-NC-SA 4.0",
        tr_noop!("TradingView open-source script by HomelessLemon."),
        tr_noop!("TradingView open-source indicator by HomelessLemon (13,661 boosts). Original source and licence header retained. https://www.tradingview.com/script/rGeVujek/"),
        []
    ),
    tv!(
        "tv-04a9de6fcdeb4a34b6c82bf53358fdae",
        tr_noop!("Volumatic Variable Index Dynamic Average [BigBeluga]"),
        Trend,
        true,
        "BigBeluga",
        "CC BY-NC-SA 4.0",
        tr_noop!("TradingView open-source script by BigBeluga."),
        tr_noop!("TradingView open-source indicator by BigBeluga (13,543 boosts). Original source and licence header retained. https://www.tradingview.com/script/llhVjhA5/"),
        []
    ),
    tv!(
        "tv-65cb6743381a42b5920a6cf523579644",
        tr_noop!("Range Filter Buy and Sell 5min - guikroth version"),
        Volatility,
        true,
        "PHVNTOM_TRADER",
        "Unspecified (open-source TV script)",
        tr_noop!("TradingView open-source script by PHVNTOM_TRADER."),
        tr_noop!("TradingView open-source indicator by PHVNTOM_TRADER (13,524 boosts). Original source and licence header retained. https://www.tradingview.com/script/J8GzFGfD/"),
        []
    ),
    tv!(
        "tv-pjqjs7qydrtllsextvm1kzmyvigbp9yw",
        tr_noop!("MavilimW"),
        Trend,
        true,
        "KivancOzbilgic",
        "Unspecified (open-source TV script)",
        tr_noop!("TradingView open-source script by KivancOzbilgic."),
        tr_noop!("TradingView open-source indicator by KivancOzbilgic (13,426 boosts). Original source and licence header retained. https://www.tradingview.com/script/IAssyObN/"),
        []
    ),
    tv!(
        "tv-c253c72883e54fa09bc0844873b26840",
        tr_noop!("Zig Zag Channels [LuxAlgo]"),
        Structure,
        true,
        "LuxAlgo",
        "CC BY-NC-SA 4.0",
        tr_noop!("TradingView open-source script by LuxAlgo."),
        tr_noop!("TradingView open-source indicator by LuxAlgo (13,391 boosts). Original source and licence header retained. https://www.tradingview.com/script/a2PJSO1p/"),
        []
    ),
    tv!(
        "tv-92ff5628d7c643419a350022e0e3866c",
        tr_noop!("Trend Targets [AlgoAlpha]"),
        Momentum,
        true,
        "AlgoAlpha",
        "MPL-2.0",
        tr_noop!("TradingView open-source script by AlgoAlpha."),
        tr_noop!("TradingView open-source indicator by AlgoAlpha (13,386 boosts). Original source and licence header retained. https://www.tradingview.com/script/OXsSm5NV/"),
        []
    ),
    tv!(
        "tv-o0ibyax4gfx9a3lcv3vqkjibsqjrgfvp",
        tr_noop!("Volume Profile [LuxAlgo]"),
        VolumeFlow,
        false,
        "LuxAlgo",
        "CC BY-NC-SA 4.0",
        tr_noop!("TradingView open-source script by LuxAlgo."),
        tr_noop!("TradingView open-source indicator by LuxAlgo (13,195 boosts). Original source and licence header retained. https://www.tradingview.com/script/5MggSfGG/"),
        []
    ),
    tv!(
        "tv-ra5bw3nfcybvmnbufdz94xaytn6f3ae6",
        tr_noop!("UT Bot"),
        Trend,
        true,
        "Yo_adriiiiaan",
        "Unspecified (open-source TV script)",
        tr_noop!("TradingView open-source script by Yo_adriiiiaan."),
        tr_noop!("TradingView open-source indicator by Yo_adriiiiaan (13,162 boosts). Original source and licence header retained. https://www.tradingview.com/script/whJATyGU/"),
        []
    ),
    tv!(
        "tv-6wei0chxvos0qb6pqjqbbrzunetdvhnk",
        tr_noop!("Trend Type Indicator by BobRivera990"),
        Momentum,
        false,
        "BobRivera990",
        "MPL-2.0",
        tr_noop!("TradingView open-source script by BobRivera990."),
        tr_noop!("TradingView open-source indicator by BobRivera990 (13,051 boosts). Original source and licence header retained. https://www.tradingview.com/script/zsDLpeBT/"),
        []
    ),
    tv!(
        "tv-jcoggayh6s6pl0pmtylz7xnd16h4d50e",
        tr_noop!("Support Resistance - Dynamic"),
        Structure,
        true,
        "LonesomeTheBlue",
        "MPL-2.0",
        tr_noop!("TradingView open-source script by LonesomeTheBlue."),
        tr_noop!("TradingView open-source indicator by LonesomeTheBlue (13,023 boosts). Original source and licence header retained. https://www.tradingview.com/script/cNak2A5M/"),
        []
    ),
    tv!(
        "tv-1fc29950178c42a1a88f52a18161dd53",
        tr_noop!("Precision Sniper [WillyAlgoTrader]"),
        Trend,
        true,
        "WillyAlgoTrader",
        "Unspecified (open-source TV script)",
        tr_noop!("TradingView open-source script by WillyAlgoTrader."),
        tr_noop!("TradingView open-source indicator by WillyAlgoTrader (12,956 boosts). Original source and licence header retained. https://www.tradingview.com/script/IZj18oYZ/"),
        []
    ),

];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::scripts::registry::LibraryRegistry;
    use degenview_market_core::Kline;
    use degenview_pine::compiler;
    use degenview_pine::compiler::program::SymbolInfo;
    use degenview_pine::syntax::token::{DiagnosticSeverity, Limits};
    use std::collections::HashSet;

    fn bars(count: usize) -> Vec<Kline> {
        (0..count)
            .map(|i| {
                let t = i as f64;
                let base = 100.0 + (t * 0.17).sin() * 9.0 + (t * 0.05).cos() * 6.0 + t * 0.04;
                Kline {
                    open_time: 1_700_000_000_000 + i as i64 * 3_600_000,
                    open: base - 0.4,
                    high: base + 1.8 + (t * 0.3).sin().abs(),
                    low: base - 1.8 - (t * 0.2).cos().abs(),
                    close: base + 0.5,
                    volume: 900.0 + (t * 0.4).sin().abs() * 700.0,
                    close_time: 1_700_000_000_000 + (i as i64 + 1) * 3_600_000 - 1,
                }
            })
            .collect()
    }

    fn symbol() -> SymbolInfo {
        SymbolInfo {
            ticker: "BTCUSDT".into(),
            ticker_id: "BINANCE:BTCUSDT".into(),
            currency: "USD".into(),
            kind: "crypto".into(),
            base_currency: None,
            ..SymbolInfo::default()
        }
    }

    /// The pane and the readings the MCP server hands out (`model::rsi`) are one study: they
    /// agree on every bar, including a market that does not move at all.
    #[test]
    fn the_rsi_pane_and_the_rsi_readings_agree_on_every_bar() {
        let flat = |count: usize, from: usize| -> Vec<Kline> {
            let mut series = bars(count);
            for bar in series.iter_mut().skip(from) {
                bar.open = 100.0;
                bar.high = 100.0;
                bar.low = 100.0;
                bar.close = 100.0;
            }
            series
        };
        let cases = [
            ("moving", bars(120)),
            ("flat throughout", flat(40, 0)),
            ("flat after a move", flat(60, 30)),
            ("too short", bars(10)),
        ];
        let indicator = find("rsi").unwrap();
        for (name, series) in cases {
            let (output, failure) = crate::host::pine::run_script_checked(
                indicator.source,
                &series,
                &symbol(),
                &std::collections::HashMap::new(),
            );
            assert!(failure.is_none(), "{name}");
            let pane = &output
                .plots
                .iter()
                .find(|plot| plot.title.as_deref() == Some("RSI"))
                .expect("an RSI plot")
                .values;
            let readings = crate::model::rsi(&series, 14);
            assert_eq!(pane.len(), readings.len(), "{name}");
            for (bar, (shown, read)) in pane.iter().zip(&readings).enumerate() {
                match (shown, read) {
                    (None, None) => {}
                    (Some(shown), Some(read)) => assert!(
                        (shown - read).abs() < 1e-9,
                        "{name}, bar {bar}: the pane says {shown}, the readings {read}"
                    ),
                    other => panic!("{name}, bar {bar}: {other:?}"),
                }
            }
        }
    }

    #[test]
    fn ids_are_unique_and_script_ids_name_them() {
        let ids: HashSet<&str> = ALL.iter().map(|indicator| indicator.id).collect();
        assert_eq!(ids.len(), ALL.len());
        for indicator in &ALL {
            let script_id = script_id(indicator);
            assert_eq!(
                script_id
                    .strip_prefix(SCRIPT_ID_PREFIX)
                    .and_then(find)
                    .map(|i| i.id),
                Some(indicator.id)
            );
        }
    }

    #[test]
    fn every_indicator_compiles_with_no_diagnostics_at_all() {
        let mut problems = Vec::new();
        for indicator in &ALL {
            let program = compiler::compile(indicator.source, Limits::default(), &LibraryRegistry);
            for diagnostic in &program.diagnostics {
                // Third-party scripts are kept byte-for-byte, warnings included; errors never pass.
                if indicator.author == "DegenView"
                    || diagnostic.severity == DiagnosticSeverity::Error
                {
                    problems.push(format!(
                        "{}: {:?} {}",
                        indicator.name.msgid(),
                        diagnostic.severity,
                        diagnostic.message
                    ));
                }
            }
            if program.declaration.overlay != indicator.overlay {
                problems.push(format!(
                    "{}: overlay flag disagrees with the script",
                    indicator.name.msgid()
                ));
            }
        }
        assert!(problems.is_empty(), "{problems:#?}");
    }

    #[test]
    fn the_bundled_obv_starts_on_the_second_bar_and_its_signal_on_the_twenty_second() {
        // `ta.obv` is na on the first bar, as on TradingView, so the 21-bar average of it needs bars 1
        // to 21 and is first real on bar 21.
        let obv = find("obv").expect("the bundled OBV");
        let (output, failure) = crate::host::pine::run_script_checked(
            obv.source,
            &bars(400),
            &symbol(),
            &std::collections::HashMap::new(),
        );
        assert!(failure.is_none(), "{failure:?}");
        let plotted: Vec<_> = output.plots.iter().map(|plot| &plot.values).collect();
        let first_value = |values: &[Option<f64>]| values.iter().position(Option::is_some);
        assert_eq!(plotted.len(), 2, "the line and its signal");
        assert_eq!(plotted[0][0], None);
        assert_eq!(first_value(plotted[0]), Some(1));
        assert_eq!(first_value(plotted[1]), Some(21));
        assert!(plotted[0][1..].iter().all(Option::is_some));
        assert!(plotted[1][21..].iter().all(Option::is_some));
        // A running sum of volume, so its figures are written short, as on TradingView.
        let declared = compiler::compile(obv.source, Limits::default(), &LibraryRegistry);
        assert_eq!(declared.declaration.format.as_deref(), Some("volume"));
    }

    #[test]
    fn bounded_oscillators_stay_inside_their_range() {
        // (indicator id, plot title, lowest, highest)
        let ranges: [(&str, &str, f64, f64); 13] = [
            ("rsi", "RSI", 0.0, 100.0),
            ("stochastic", "%K", 0.0, 100.0),
            ("stochastic", "%D", 0.0, 100.0),
            ("stochastic-rsi", "%K", 0.0, 100.0),
            ("williams-r", "%R", -100.0, 0.0),
            ("money-flow-index", "MFI", 0.0, 100.0),
            ("aroon", "Aroon Up", 0.0, 100.0),
            ("aroon", "Aroon Down", 0.0, 100.0),
            ("chaikin-money-flow", "CMF", -1.0, 1.0),
            ("adx-dmi", "ADX", 0.0, 100.0),
            ("adx-dmi", "+DI", 0.0, 100.0),
            ("adx-dmi", "-DI", 0.0, 100.0),
            ("cci", "CCI", -400.0, 400.0),
        ];
        for (id, title, low, high) in ranges {
            let indicator = find(id).unwrap();
            let (output, _) = crate::host::pine::run_script_checked(
                indicator.source,
                &bars(400),
                &symbol(),
                &std::collections::HashMap::new(),
            );
            let plot = output
                .plots
                .iter()
                .find(|plot| plot.title.as_deref() == Some(title))
                .unwrap_or_else(|| panic!("{id} has no plot {title}"));
            let values: Vec<f64> = plot.values.iter().flatten().copied().collect();
            assert!(
                values.len() > 300,
                "{id} {title}: only {} values",
                values.len()
            );
            for value in &values {
                assert!(
                    (low..=high).contains(value),
                    "{id} {title}: {value} is outside {low}..{high}"
                );
            }
            // A flat line would pass a range check and still be wrong.
            let spread = values.iter().cloned().fold(f64::MIN, f64::max)
                - values.iter().cloned().fold(f64::MAX, f64::min);
            assert!(spread > 1e-6, "{id} {title} is flat");
        }
    }

    #[test]
    fn every_indicator_runs_to_the_end_and_draws_something() {
        let mut problems = Vec::new();
        for indicator in &ALL {
            if indicator.author != "DegenView" {
                continue;
            }
            let (output, failure) = crate::host::pine::run_script_checked(
                indicator.source,
                &bars(300),
                &symbol(),
                &std::collections::HashMap::new(),
            );
            let drawn = output.plots.len() + output.markers.len() + output.hlines.len();
            if drawn == 0 {
                problems.push(format!("{}: draws nothing", indicator.name.msgid()));
            }
            if let Some(failure) = failure {
                let severity = if failure.severity == DiagnosticSeverity::Error {
                    "error"
                } else {
                    "diagnostic"
                };
                problems.push(format!(
                    "{}: {severity}: {}",
                    indicator.name.msgid(),
                    failure.message
                ));
            }
            // A plot that is all gaps would be a blank pane.
            for plot in &output.plots {
                if !plot.values.iter().any(|value| value.is_some())
                    && !indicator.name.msgid().contains("Fractals")
                {
                    problems.push(format!(
                        "{}: plot {:?} has no values",
                        indicator.name.msgid(),
                        plot.title
                    ));
                }
            }
        }
        assert!(problems.is_empty(), "{problems:#?}");
    }

    /// `fill()` between two plots or two hlines: each call in a bundled script reaches the output.
    #[test]
    fn every_fill_a_bundled_script_asks_for_is_produced() {
        use degenview_pine::outputs::FillAnchors;

        let mut problems = Vec::new();
        for indicator in &ALL {
            if indicator.author != "DegenView" {
                continue;
            }
            let asked = indicator.source.matches("\nfill(").count();
            let (output, _) = crate::host::pine::run_script_checked(
                indicator.source,
                &bars(300),
                &symbol(),
                &std::collections::HashMap::new(),
            );
            let resolved = output.fills.iter().all(|fill| match fill.anchors {
                FillAnchors::Plots(a, b) => [a, b]
                    .iter()
                    .all(|id| output.plots.iter().any(|plot| plot.id == *id)),
                FillAnchors::Hlines(a, b) => [a, b]
                    .iter()
                    .all(|id| output.hlines.iter().any(|line| line.id == *id)),
            });
            // A band between two levels spans the pane, which takes a `const` colour.
            let bars_only = output
                .fills
                .iter()
                .any(|fill| matches!(fill.anchors, FillAnchors::Hlines(..)) && !fill.constant);
            if bars_only {
                problems.push(format!(
                    "{}: a level fill stops at the bars",
                    indicator.name.msgid()
                ));
            }
            if !resolved {
                problems.push(format!("{}: a fill spans nothing", indicator.name.msgid()));
            }
            if output.fills.len() != asked {
                problems.push(format!(
                    "{}: {} of {asked} fills",
                    indicator.name.msgid(),
                    output.fills.len()
                ));
            }
        }
        assert!(problems.is_empty(), "{problems:#?}");
    }
}