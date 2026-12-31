//! Pine v4/v5 source compatibility: rewrites old top-level names to their v6 counterparts
//! before lexing. The stored source stays untouched; only the compiler sees the rewritten text.

fn is_ident_start(c: char) -> bool {
    c == '_' || c.is_ascii_alphabetic()
}

fn is_ident_part(c: char) -> bool {
    c == '_' || c.is_ascii_alphanumeric()
}

fn legacy_name(name: &str) -> Option<&'static str> {
    Some(match name {
        "study" => "indicator",
        "security" => "request.security",
        "financial" => "request.financial",
        "tickerid" => "ticker.new",
        "heikinashi" => "ticker.heikinashi",
        "renko" => "ticker.renko",
        "kagi" => "ticker.kagi",
        "linebreak" => "ticker.linebreak",
        "pointfigure" => "ticker.pointfigure",
        "sma" => "ta.sma",
        "ema" => "ta.ema",
        "rma" => "ta.rma",
        "wma" => "ta.wma",
        "vwma" => "ta.vwma",
        "hma" => "ta.hma",
        "swma" => "ta.swma",
        "alma" => "ta.alma",
        "kama" => "ta.kama",
        "rsi" => "ta.rsi",
        "cci" => "ta.cci",
        "cmo" => "ta.cmo",
        "macd" => "ta.macd",
        "bb" => "ta.bb",
        "stoch" => "ta.stoch",
        "atr" => "ta.atr",
        "tr" => "ta.tr",
        "highest" => "ta.highest",
        "lowest" => "ta.lowest",
        "highestbars" => "ta.highestbars",
        "lowestbars" => "ta.lowestbars",
        "change" => "ta.change",
        "rising" => "ta.rising",
        "falling" => "ta.falling",
        "crossover" => "ta.crossover",
        "crossunder" => "ta.crossunder",
        "cross" => "ta.cross",
        "valuewhen" => "ta.valuewhen",
        "barssince" => "ta.barssince",
        "linreg" => "ta.linreg",
        "stdev" => "ta.stdev",
        "variance" => "ta.variance",
        "correlation" => "ta.correlation",
        "median" => "ta.median",
        "percentile_linear_interpolation" => "ta.percentile_linear_interpolation",
        "percentile_nearest_rank" => "ta.percentile_nearest_rank",
        "percentrank" => "ta.percentrank",
        "cum" => "ta.cum",
        "sar" => "ta.sar",
        "pivothigh" => "ta.pivothigh",
        "pivotlow" => "ta.pivotlow",
        "vwap" => "ta.vwap",
        "supertrend" => "ta.supertrend",
        "mfi" => "ta.mfi",
        "obv" => "ta.obv",
        "wpr" => "ta.wpr",
        "tsi" => "ta.tsi",
        "mom" => "ta.mom",
        "roc" => "ta.roc",
        "dev" => "ta.dev",
        "cog" => "ta.cog",
        "trix" => "ta.trix",
        "max" => "math.max",
        "min" => "math.min",
        "abs" => "math.abs",
        "ceil" => "math.ceil",
        "floor" => "math.floor",
        "round" => "math.round",
        "round_to_mintick" => "math.round_to_mintick",
        "sqrt" => "math.sqrt",
        "pow" => "math.pow",
        "log" => "math.log",
        "log10" => "math.log10",
        "exp" => "math.exp",
        "sign" => "math.sign",
        "sin" => "math.sin",
        "cos" => "math.cos",
        "tan" => "math.tan",
        "asin" => "math.asin",
        "acos" => "math.acos",
        "atan" => "math.atan",
        "todegrees" => "math.todegrees",
        "toradians" => "math.toradians",
        "random" => "math.random",
        "avg" => "math.avg",
        "sum" => "math.sum",
        "tostring" => "str.tostring",
        "tonumber" => "str.tonumber",
        _ => return None,
    })
}

fn type_function(name: &str) -> Option<&'static str> {
    Some(match name {
        "input.integer" | "integer_" | "integer" => "input.int",
        "input.float" | "float_" | "float" => "input.float",
        "input.bool" | "bool_" | "bool" => "input.bool",
        "input.source" | "source" => "input.source",
        "input.string" | "string_" | "string" => "input.string",
        "input.color" | "color_" => "input.color",
        "input.timeframe" | "input.resolution" | "resolution" => "input.timeframe",
        "input.symbol" => "input.symbol",
        "input.session" => "input.session",
        "input.price" => "input.price",
        _ => return None,
    })
}

/// Index just past the matching `)` of a call whose `(` is at `open`.
fn call_end(source: &str, open: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut depth = 0usize;
    let mut i = open;
    while i < bytes.len() {
        match bytes[i] {
            b'"' | b'\'' => {
                let quote = bytes[i];
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' {
                        i += 2;
                        continue;
                    }
                    if bytes[i] == quote {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
            }
            b'/' if source[i..].starts_with("//") => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'(' => {
                depth += 1;
                i += 1;
            }
            b')' => {
                depth -= 1;
                i += 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => i += 1,
        }
    }
    None
}

/// Splits call arguments on top-level commas. Returns `(start, end)` byte offsets inside `inner`.
fn split_args(inner: &str) -> Vec<(usize, usize)> {
    let bytes = inner.as_bytes();
    let mut result = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'"' | b'\'' => {
                let quote = bytes[i];
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' {
                        i += 2;
                        continue;
                    }
                    if bytes[i] == quote {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
            }
            b'(' | b'[' | b'{' => {
                depth += 1;
                i += 1;
            }
            b')' | b']' | b'}' => {
                depth = depth.saturating_sub(1);
                i += 1;
            }
            b',' if depth == 0 => {
                result.push((start, i));
                start = i + 1;
                i += 1;
            }
            _ => i += 1,
        }
    }
    result.push((start, bytes.len()));
    result
}

/// `key = value` at the outside of one argument, excluding `==`, `!=`, `<=`, `>=` and `:=`.
fn split_keyword(arg: &str) -> Option<(&str, &str)> {
    let bytes = arg.as_bytes();
    let mut depth = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'"' | b'\'' => {
                let quote = bytes[i];
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' {
                        i += 2;
                        continue;
                    }
                    if bytes[i] == quote {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
            }
            b'(' | b'[' | b'{' => {
                depth += 1;
                i += 1;
            }
            b')' | b']' | b'}' => {
                depth = depth.saturating_sub(1);
                i += 1;
            }
            b'=' if depth == 0 => {
                let prev = if i > 0 { bytes[i - 1] } else { b' ' };
                let next = bytes.get(i + 1).copied().unwrap_or(b' ');
                if !matches!(prev, b'=' | b'!' | b'<' | b'>' | b':') && next != b'=' {
                    let key = arg[..i].trim();
                    if !key.is_empty() && key.chars().all(|c| is_ident_part(c) || c == '.') {
                        return Some((key, arg[i + 1..].trim()));
                    }
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    None
}

fn rewrite_input(raw_args: Vec<String>) -> String {
    let args: Vec<String> = raw_args.into_iter().map(|a| upgrade(&a)).collect();
    let mut chosen: Option<&'static str> = None;
    let mut kept: Vec<String> = Vec::new();
    let mut has_range = false;
    let mut has_options = false;
    let mut option_is_string = false;
    let mut first_positional: Option<&str> = None;
    for arg in &args {
        let trimmed = arg.trim();
        if let Some((key, value)) = split_keyword(trimmed) {
            match key {
                "type" => {
                    chosen = type_function(value.trim());
                    if chosen.is_some() {
                        continue;
                    }
                }
                "minval" | "maxval" | "step" => has_range = true,
                "options" => {
                    has_options = true;
                    option_is_string = value.contains('"') || value.contains('\'');
                }
                _ => {}
            }
        } else if first_positional.is_none() {
            first_positional = Some(trimmed);
        }
        kept.push(arg.clone());
    }
    if chosen.is_none() && has_options {
        chosen = if option_is_string {
            Some("input.string")
        } else {
            Some("input.int")
        };
    }
    if chosen.is_none() && has_range {
        let default = first_positional.or_else(|| {
            kept.iter().find_map(|a| {
                split_keyword(a.trim())
                    .filter(|(k, _)| *k == "defval")
                    .map(|(_, v)| v)
            })
        });
        chosen = Some(if default.is_some_and(|v| v.contains('.')) {
            "input.float"
        } else {
            "input.int"
        });
    }
    let name = chosen.unwrap_or("input");
    format!("{name}({})", kept.join(", "))
}

/// Rewrites legacy call arguments for a call that has compatibility rules. Returns the new
/// source for the whole call, or `None` when the call is unchanged.
fn rewrite_call(name: &str, inner: &str) -> Option<String> {
    let spans = split_args(inner);
    let mut args: Vec<String> = spans
        .iter()
        .map(|(s, e)| upgrade(&inner[*s..*e]).trim().to_owned())
        .collect();
    match name {
        "input" => {
            let any_legacy = args.iter().any(|a| {
                split_keyword(a).is_some_and(|(k, _)| {
                    matches!(k, "type" | "minval" | "maxval" | "step" | "options")
                })
            });
            if any_legacy {
                return Some(rewrite_input(args));
            }
        }
        "plot" | "plotshape" | "plotchar" | "plotarrow" | "plotcandle" | "plotbar" | "fill" | "bgcolor"
        | "barcolor" => {
            let mut transp: Option<String> = None;
            let mut kept: Vec<String> = Vec::new();
            for arg in args.drain(..) {
                if let Some((key, value)) = split_keyword(&arg) {
                    if key == "transp" {
                        transp = Some(value.to_owned());
                        continue;
                    }
                }
                kept.push(arg);
            }
            if let Some(transp) = transp {
                for arg in kept.iter_mut() {
                    if let Some((key, value)) = split_keyword(arg) {
                        if key == "color" {
                            *arg = format!("color = color.new({value}, {transp})");
                            break;
                        }
                    }
                }
            }
            return Some(format!("{name}({})", kept.join(", ")));
        }
        "indicator" | "study" => {
            let before = args.len();
            args.retain(|arg| !split_keyword(arg).is_some_and(|(k, _)| k == "resolution"));
            if args.len() != before {
                return Some(format!("{name}({})", args.join(", ")));
            }
        }
        _ => {}
    }
    None
}

/// Drops the v3-compat alias lines some v4 scripts carry (`bool_ = input.bool`). Our own type
/// mapping recognises those alias names directly, so the assignment is noise.
fn drop_type_alias_lines(source: &str) -> String {
    source
        .split_inclusive('\n')
        .map(|line| {
            let trimmed = line.trim();
            let is_alias = trimmed.split_once('=').is_some_and(|(lhs, rhs)| {
                matches!(lhs.trim(), "bool_" | "integer_" | "float_" | "string_" | "source")
                    && matches!(
                        rhs.trim(),
                        "input.bool"
                            | "input.integer"
                            | "input.float"
                            | "input.string"
                            | "input.source"
                            | "input.resolution"
                            | "input.symbol"
                            | "input.session"
                    )
            });
            if is_alias {
                line.chars().map(|c| if c == '\n' { '\n' } else { ' ' }).collect()
            } else {
                line.to_owned()
            }
        })
        .collect()
}

/// Names the script itself defines with `name(params) =>`; a legacy builtin spelling used as a
/// user function (some old scripts define `wpr(length) => …`) must stay the script's own name.
fn user_function_names(source: &str) -> std::collections::HashSet<String> {
    let mut names = std::collections::HashSet::new();
    for line in source.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("//") {
            continue;
        }
        let Some(open) = trimmed.find('(') else { continue };
        let name = trimmed[..open].trim();
        if name.is_empty() || !name.chars().all(|c| is_ident_part(c)) {
            continue;
        }
        let Some(close) = trimmed[open..].find(')') else { continue };
        if trimmed[open + close + 1..].trim_start().starts_with("=>") {
            names.insert(name.to_owned());
        }
    }
    names
}

/// Upgrades a v4/v5 source fragment.
pub fn upgrade(source: &str) -> String {
    let source = drop_type_alias_lines(source).replace("var chart.point[] ", "var ");
    let user_functions = user_function_names(&source);
    let mut out = String::with_capacity(source.len() + source.len() / 20);
    let bytes = source.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let rest = &source[i..];
        let ch = rest.chars().next().unwrap();
        if rest.starts_with("//") {
            let end = rest.find('\n').map_or(bytes.len(), |n| i + n);
            out.push_str(&source[i..end]);
            i = end;
            continue;
        }
        if ch == '"' || ch == '\'' {
            let quote = bytes[i];
            let start = i;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            out.push_str(&source[start..i.min(bytes.len())]);
            continue;
        }
        if is_ident_start(ch) {
            let start = i;
            i += ch.len_utf8();
            while i < bytes.len() && is_ident_part(bytes[i] as char) {
                i += 1;
            }
            let name = &source[start..i];
            let namespaced = out.trim_end().ends_with('.');
            if !namespaced && name == "range" {
                // `range` is a reserved word in Pine v6 (ta.range); old scripts use it as a name.
                out.push_str("range_legacy");
                continue;
            }
            let mut j = i;
            while j < bytes.len() && (bytes[j] == b' ' || bytes[j] == b'\t') {
                j += 1;
            }
            if !namespaced && j < bytes.len() && bytes[j] == b'(' {
                if let Some(close) = call_end(&source, j) {
                    if user_functions.contains(name) {
                        out.push_str(name);
                        continue;
                    }
                    let inner = &source[j + 1..close - 1];
                    let args = split_args(inner);
                    if name == "iff" && args.len() == 3 {
                        let a: Vec<String> = args
                            .iter()
                            .map(|(s, e)| upgrade(&inner[*s..*e]).trim().to_owned())
                            .collect();
                        out.push_str(&format!("({} ? {} : {})", a[0], a[1], a[2]));
                        i = close;
                        continue;
                    }
                    let effective = legacy_name(name).unwrap_or(name);
                    if let Some(rewritten) = rewrite_call(effective, inner) {
                        out.push_str(&rewritten);
                        i = close;
                        continue;
                    }
                    if let Some(replacement) = legacy_name(name) {
                        out.push_str(replacement);
                        continue;
                    }
                }
            }
            if !namespaced && matches!(name, "tr" | "obv") {
                out.push_str(legacy_name(name).unwrap());
                continue;
            }
            if namespaced && out.trim_end().ends_with("label.") {
                match name {
                    "style_labelup" => {
                        out.push_str("style_label_up");
                        continue;
                    }
                    "style_labeldown" => {
                        out.push_str("style_label_down");
                        continue;
                    }
                    "style_labelleft" => {
                        out.push_str("style_label_left");
                        continue;
                    }
                    "style_labelright" => {
                        out.push_str("style_label_right");
                        continue;
                    }
                    _ => {}
                }
            }
            out.push_str(name);
            continue;
        }
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::upgrade;

    #[test]
    fn rewrites_legacy_calls_and_input_type() {
        let source = "study(\"T\")\nlen = input(title=\"L\", type=input.integer, defval=14)\nplot(sma(close, len))\n";
        let out = upgrade(source);
        assert!(out.contains("indicator(\"T\")"));
        assert!(out.contains("input.int("));
        assert!(out.contains("ta.sma("));
        assert!(!out.contains("type=input.integer"));
    }

    #[test]
    fn iff_becomes_a_ternary_and_strings_are_untouched() {
        let source = "x = iff(close > open, \"sma(1)\", \"b\")\nplot(x)\n";
        let out = upgrade(source);
        assert!(out.contains("(close > open ? \"sma(1)\" : \"b\")"));
    }

    #[test]
    fn transparency_moves_into_color_new() {
        let out = upgrade("plot(close, color=color.red, transp=50)\n");
        assert!(out.contains("color.new(color.red, 50)"));
        assert!(!out.contains("transp"));
    }

    #[test]
    fn legacy_input_aliases_and_range_args_pick_a_typed_input() {
        let out = upgrade("a = input(14, minval=1, title=\"L\")\nb = input(1.5, step=0.1)\nc = input(\"x\", options=[\"x\", \"y\"])\n");
        assert!(out.contains("input.int(14"));
        assert!(out.contains("input.float(1.5"));
        assert!(out.contains("input.string(\"x\""));
    }
}
