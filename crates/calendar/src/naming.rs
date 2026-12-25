//! Reading releases for a Chinese reader: the provider's English name in Chinese, and which way
//! the figures push risk assets (stocks, crypto) once the actual is out.
//!
//! The translation is a phrase table over the provider's names, not a claim to cover every
//! release: an unknown name stays as the provider wrote it. The direction is the usual market
//! reading: inflation, central-bank rates, wages and higher unemployment read bearish; growth,
//! jobs, sales and confidence read bullish.

#[cfg(test)]
mod tests;

use super::Sector;

/// Which way a surprise pushes risk assets, as a reader takes it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Direction {
    /// Risk-on: stocks and crypto favoured.
    Bullish,
    /// Risk-off: stocks and crypto under pressure.
    Bearish,
    /// In line with the forecast.
    Flat,
}

/// Whether the release's figure is good or bad for risk assets when it comes out above forecast.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Higher {
    Bullish,
    Bearish,
    Neutral,
}

/// Phrases replaced longest first, so "core cpi" wins over "cpi" and "mni chicago business
/// barometer" over "barometer". Matched case-insensitively on word boundaries.
const PHRASES: &[(&str, &str)] = &[
    ("mni chicago business barometer", "MNI芝加哥商业景气指数"),
    ("eia crude oil stocks change", "EIA原油库存变化"),
    ("eia natural gas storage change", "EIA天然气库存变化"),
    ("ism manufacturing prices", "ISM制造业物价"),
    ("ism manufacturing pmi", "ISM制造业PMI"),
    ("ism services pmi", "ISM服务业PMI"),
    ("ism non-manufacturing pmi", "ISM非制造业PMI"),
    ("ism non-manufacturing prices", "ISM非制造业物价"),
    ("university of michigan consumer sentiment", "密歇根大学消费者信心"),
    ("university of michigan inflation expectations", "密歇根大学通胀预期"),
    ("initial jobless claims", "初请失业金人数"),
    ("continuing jobless claims", "续请失业金人数"),
    ("jobless claims", "失业金申请人数"),
    ("non-farm payrolls", "非农就业人口"),
    ("nonfarm payrolls", "非农就业人口"),
    ("average hourly earnings", "平均时薪"),
    ("average weekly earnings", "平均周薪"),
    ("federal funds rate", "联邦基金利率"),
    ("interest rate decision", "利率决议"),
    ("rate decision", "利率决议"),
    ("monetary policy statement", "货币政策声明"),
    ("monetary policy meeting minutes", "货币政策会议纪要"),
    ("monetary policy", "货币政策"),
    ("fiscal policy", "财政政策"),
    ("press conference", "新闻发布会"),
    ("core consumer price index", "核心CPI"),
    ("consumer price index", "CPI"),
    ("core producer price index", "核心PPI"),
    ("producer price index", "PPI"),
    ("core pce price index", "核心PCE物价指数"),
    ("pce price index", "PCE物价指数"),
    ("crude oil inventories", "原油库存"),
    ("natural gas storage", "天然气库存"),
    ("consumer confidence", "消费者信心指数"),
    ("consumer sentiment", "消费者信心指数"),
    ("business confidence", "商业信心指数"),
    ("manufacturing pmi", "制造业PMI"),
    ("services pmi", "服务业PMI"),
    ("composite pmi", "综合PMI"),
    ("chicago pmi", "芝加哥PMI"),
    ("industrial production", "工业产出"),
    ("manufacturing production", "制造业产出"),
    ("retail sales", "零售销售"),
    ("housing starts", "新屋开工"),
    ("building permits", "营建许可"),
    ("new home sales", "新屋销售"),
    ("existing home sales", "成屋销售"),
    ("durable goods orders", "耐用品订单"),
    ("factory orders", "工厂订单"),
    ("industrial orders", "工业订单"),
    ("trade balance", "贸易帐"),
    ("current account", "经常帐"),
    ("government budget", "政府预算"),
    ("unemployment rate", "失业率"),
    ("employment change", "就业人数变化"),
    ("core cpi", "核心CPI"),
    ("core ppi", "核心PPI"),
    ("core pce", "核心PCE"),
    ("m/m", "月率"),
    ("y/y", "年率"),
    ("q/q", "季率"),
    ("w/w", "周率"),
    ("cpi", "CPI"),
    ("ppi", "PPI"),
    ("pce", "PCE"),
    ("gdp", "GDP"),
    ("m2", "M2"),
    ("m3", "M3"),
    ("fomc", "美联储"),
    ("ecb", "欧央行"),
    ("boj", "日本央行"),
    ("boe", "英国央行"),
    ("rba", "澳洲联储"),
    ("rbnz", "新西兰联储"),
    ("snb", "瑞士央行"),
    ("boc", "加拿大央行"),
    ("speech", "讲话"),
    ("statement", "声明"),
    ("minutes", "纪要"),
    ("meeting", "会议"),
    ("report", "报告"),
    ("index", "指数"),
    ("change", "变化"),
    ("survey", "调查"),
    ("sentiment", "情绪"),
    ("confidence", "信心"),
    ("expectations", "预期"),
    ("inventories", "库存"),
    ("stocks", "库存"),
    ("orders", "订单"),
    ("sales", "销售"),
    ("production", "产出"),
    ("prices", "物价"),
    ("price", "价格"),
    ("claims", "申请"),
    ("rate", "率"),
    ("growth", "增长"),
    ("spending", "支出"),
    ("income", "收入"),
    ("employment", "就业"),
    ("unemployment", "失业"),
    ("trade", "贸易"),
    ("balance", "差额"),
    ("deficit", "赤字"),
    ("debt", "债务"),
    ("auction", "拍卖"),
    ("credit", "信贷"),
    ("loans", "贷款"),
    ("money", "货币"),
    ("supply", "供应"),
];

/// The release's name in Chinese when the provider's wording is known, else `None` (the caller
/// keeps the English name). A single pass from left to right with the longest phrase at each
/// position, so a replacement is never translated again.
pub fn chinese_name(name: &str) -> Option<String> {
    let lower = name.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut out = String::new();
    let mut replaced = false;
    let mut i = 0;
    while i < name.len() {
        if i == 0 || !bytes[i - 1].is_ascii_alphanumeric() {
            let mut best: Option<(usize, &str)> = None;
            for (phrase, chinese) in PHRASES {
                let end = i + phrase.len();
                if lower[i..].starts_with(phrase)
                    && (end == bytes.len() || !bytes[end].is_ascii_alphanumeric())
                    && best.is_none_or(|(len, _)| phrase.len() > len)
                {
                    best = Some((phrase.len(), chinese));
                }
            }
            if let Some((len, chinese)) = best {
                out.push_str(chinese);
                i += len;
                replaced = true;
                continue;
            }
        }
        let ch = name[i..].chars().next().expect("char boundary");
        out.push(ch);
        i += ch.len_utf8();
    }
    if !replaced {
        return None;
    }
    let collapsed = out.split_whitespace().collect::<Vec<_>>().join(" ");
    Some(collapsed)
}

/// The release's direction once its actual is known: `None` without an actual, a forecast or a
/// market reading.
pub fn direction(
    name: &str,
    sector: Option<Sector>,
    actual: Option<f64>,
    forecast: Option<f64>,
    digits: u8,
) -> Option<Direction> {
    read(name, sector, actual?, forecast?, digits)
}

/// The direction the forecast itself points to before the release: what the figure would read as
/// if it comes in at the forecast, against the prior. `None` without both or a market reading.
pub fn outlook(
    name: &str,
    sector: Option<Sector>,
    forecast: Option<f64>,
    prior: Option<f64>,
    digits: u8,
) -> Option<Direction> {
    read(name, sector, forecast?, prior?, digits)
}

/// Compare `left` against `right` and read the surprise by the event's polarity.
fn read(
    name: &str,
    sector: Option<Sector>,
    left: f64,
    right: f64,
    digits: u8,
) -> Option<Direction> {
    let tolerance = 0.5 * 10f64.powi(-i32::from(digits.min(6)));
    let difference = left - right;
    if difference.abs() < tolerance {
        return Some(Direction::Flat);
    }
    let higher = higher_read(name, sector);
    let above = difference > 0.0;
    match (higher, above) {
        (Higher::Bearish, true) | (Higher::Bullish, false) => Some(Direction::Bearish),
        (Higher::Bullish, true) | (Higher::Bearish, false) => Some(Direction::Bullish),
        (Higher::Neutral, _) => None,
    }
}

/// How an above-forecast figure is read; a higher unemployment rate or claim count is read the
/// way a weak economy is, whatever its sector.
fn higher_read(name: &str, sector: Option<Sector>) -> Higher {
    let lower = name.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| lower.contains(word));
    if has(&[
        "unemployment",
        "jobless claims",
        "layoffs",
        "crude oil inventories",
        "crude oil stocks",
        "natural gas storage",
    ]) {
        return Higher::Bearish;
    }
    if has(&[
        "cpi",
        "ppi",
        "pce",
        "inflation",
        "price index",
        "producer price",
        "consumer price",
        "wage",
        "hourly earnings",
        "interest rate",
        "rate decision",
        "federal funds",
        "fomc",
        "monetary policy",
        "money supply",
        "deficit",
        "debt",
    ]) {
        return Higher::Bearish;
    }
    if has(&[
        "gdp",
        "pmi",
        "retail sales",
        "industrial production",
        "manufacturing",
        "services",
        "nonfarm",
        "non-farm",
        "payroll",
        "employment change",
        "adp",
        "trade balance",
        "exports",
        "imports",
        "consumer confidence",
        "consumer sentiment",
        "business confidence",
        "durable goods",
        "factory orders",
        "housing starts",
        "building permits",
        "home sales",
        "industrial orders",
        "zew",
        "ifo",
        "investment",
    ]) {
        return Higher::Bullish;
    }
    match sector {
        Some(Sector::Prices | Sector::Money) => Higher::Bearish,
        Some(
            Sector::Gdp
            | Sector::Jobs
            | Sector::Trade
            | Sector::Business
            | Sector::Consumer
            | Sector::Housing,
        ) => Higher::Bullish,
        _ => Higher::Neutral,
    }
}
