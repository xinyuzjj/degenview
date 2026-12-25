use super::*;

#[test]
fn the_common_releases_are_named_in_chinese() {
    let retail = chinese_name("Retail Sales m/m").expect("known");
    assert!(retail.contains("零售销售"), "{retail}");
    assert!(retail.contains("月率"), "{retail}");
    let chicago = chinese_name("MNI Chicago Business Barometer").expect("known");
    assert!(chicago.contains("芝加哥"), "{chicago}");
    let oil = chinese_name("EIA Crude Oil Stocks Change").expect("known");
    assert!(oil.contains("原油库存"), "{oil}");
    let pmi = chinese_name("Manufacturing PMI").expect("known");
    assert_eq!(pmi, "制造业PMI");
    let claims = chinese_name("Initial Jobless Claims").expect("known");
    assert!(claims.contains("初请失业金"), "{claims}");
    let core = chinese_name("Core CPI y/y").expect("known");
    assert!(core.contains("核心CPI"), "{core}");
    assert!(core.contains("年率"), "{core}");
}

#[test]
fn an_unknown_name_stays_english() {
    assert!(chinese_name("Zzz Qqq").is_none());
    assert!(chinese_name("Widget").is_none());
}

#[test]
fn an_above_forecast_inflation_reads_bearish_and_a_miss_bullish() {
    let cpi = Some(Sector::Prices);
    assert_eq!(direction("CPI m/m", cpi, Some(3.0), Some(2.9), 1), Some(Direction::Bearish));
    assert_eq!(direction("CPI m/m", cpi, Some(2.8), Some(2.9), 1), Some(Direction::Bullish));
    assert_eq!(direction("CPI m/m", cpi, Some(2.9), Some(2.9), 1), Some(Direction::Flat));
    assert_eq!(direction("CPI m/m", cpi, None, Some(2.9), 1), None);
}

#[test]
fn growth_and_jobs_read_bullish_when_stronger_and_unemployment_bearish() {
    let jobs = Some(Sector::Jobs);
    assert_eq!(
        direction("Non-Farm Payrolls", jobs, Some(200.0), Some(180.0), 0),
        Some(Direction::Bullish)
    );
    assert_eq!(
        direction("Non-Farm Payrolls", jobs, Some(150.0), Some(180.0), 0),
        Some(Direction::Bearish)
    );
    assert_eq!(
        direction("Unemployment Rate", jobs, Some(4.5), Some(4.2), 1),
        Some(Direction::Bearish)
    );
    assert_eq!(
        direction("Unemployment Rate", jobs, Some(4.0), Some(4.2), 1),
        Some(Direction::Bullish)
    );
    assert_eq!(
        direction("Manufacturing PMI", Some(Sector::Business), Some(51.0), Some(50.0), 1),
        Some(Direction::Bullish)
    );
}

#[test]
fn before_the_actual_the_forecast_against_the_prior_is_read() {
    let prices = Some(Sector::Prices);
    // Forecast CPI above the prior: expected to read bearish.
    assert_eq!(
        outlook("CPI m/m", prices, Some(2.8), Some(2.5), 1),
        Some(Direction::Bearish)
    );
    assert_eq!(
        outlook("CPI m/m", prices, Some(2.2), Some(2.5), 1),
        Some(Direction::Bullish)
    );
    assert_eq!(
        outlook("Manufacturing PMI", Some(Sector::Business), Some(51.0), Some(50.0), 1),
        Some(Direction::Bullish)
    );
    assert_eq!(outlook("CPI m/m", prices, Some(2.5), Some(2.5), 1), Some(Direction::Flat));
    assert_eq!(outlook("CPI m/m", prices, None, Some(2.5), 1), None);
    assert_eq!(outlook("CPI m/m", prices, Some(2.5), None, 1), None);
}

#[test]
fn a_release_with_no_reading_has_no_direction() {
    assert_eq!(
        direction("Holiday", Some(Sector::Holidays), Some(1.0), Some(0.0), 1),
        None
    );
}
