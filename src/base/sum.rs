//! Sums typed into the search field.
use std::f64::consts;

/// The value, if this is a sum and not just a number or a word: + - * / ^ % (also × ÷ − and "x" between numbers), brackets,
/// decimal point or comma, "20% of 340", "340 + 20%", sqrt, sin, cos, tan (degrees), ln, log, abs, round, pi, e, and thousands
/// separators where they cannot be misread. Open brackets at the end are forgiven. Never panics, gives None instead of
/// infinity or NaN, and stops at a sensible depth.
///
/// `comma`: here the decimals come after a comma, so that "1.500" is most likely a thousand and more.
pub fn eval(s: &str, comma: bool) -> Option<f64> {
    whole(s, comma).filter(|v| v.1).map(|v| v.0)
}
/// The same for a number that may stand alone, such as the one in "5 km in mi".
pub fn value(s: &str, comma: bool) -> Option<f64> {
    whole(s, comma).map(|v| v.0)
}
/// The value of all of it, and whether anything was calculated.
fn whole(s: &str, comma: bool) -> Option<(f64, bool)> {
    // Longer than any sum anybody types. This also bounds the work for what somebody pastes.
    if s.len() > LONGEST {
        return None;
    }
    let tokens = read(s.trim().trim_end_matches('='), comma)?;
    let mut p = Parser { tokens: &tokens, at: 0, depth: 0, worked: false };
    let v = p.sum()?.v;
    (p.at == tokens.len()).then_some((v, p.worked))
}
/// As `show` writes it, with a comma before the decimals where that is how it is done.
pub fn shown(v: f64, comma: bool) -> String {
    let s = show(v);
    if comma {
        s.replace('.', ",")
    } else {
        s
    }
}
/// As a person would write it: up to 10 significant digits, no trailing zeros, no "-0", scientific only when very large or small.
/// A large number keeps all of its digits before the decimal sign and two after it, up to the fifteen that can be trusted.
pub fn show(v: f64) -> String {
    if !v.is_finite() {
        return String::new();
    }
    if v == 0.0 {
        return "0".into();
    }
    // Ten digits and the power of ten, rounded by the formatter.
    let mut ten = format!("{v:.9e}");
    let above = ten.split_once('e').and_then(|p| p.1.parse::<usize>().ok()).filter(|p| (8..15).contains(p));
    if let Some(power) = above {
        ten = format!("{v:.*e}", (power + 2).min(14));
    }
    let Some((digits, power)) = ten.split_once('e') else { return ten };
    match (power.parse::<i32>(), ten.parse::<f64>()) {
        // Printed again, the rounded value takes no more digits than it needs.
        (Ok(-9..15), Ok(rounded)) => format!("{rounded}"),
        // Kept as text: the largest number there is would round to infinity.
        _ => format!("{}e{power}", digits.trim_end_matches('0').trim_end_matches('.')),
    }
}

const LONGEST: usize = 500;
const DEEPEST: usize = 64;

#[derive(Clone, Copy, PartialEq)]
enum Func {
    Sqrt,
    Sin,
    Cos,
    Tan,
    Ln,
    Log,
    Log2,
    Abs,
    Round,
}
impl Func {
    fn of(self, x: f64) -> Option<f64> {
        // What should be nothing is not left as a crumb of 1e-16.
        let clean = |v: f64| if v.abs() < 1e-12 { 0.0 } else { v };
        let v = match self {
            Func::Sqrt => x.sqrt(),
            // Whole turns are taken off first, which loses nothing and keeps large angles right.
            Func::Sin => clean((x % 360.0).to_radians().sin()),
            Func::Cos => clean((x % 360.0).to_radians().cos()),
            Func::Tan if (x.rem_euclid(180.0) - 90.0).abs() < 1e-9 => return None,
            Func::Tan => clean((x % 180.0).to_radians().tan()),
            Func::Ln => x.ln(),
            Func::Log => x.log10(),
            Func::Log2 => x.log2(),
            Func::Abs => x.abs(),
            Func::Round => x.round(),
        };
        v.is_finite().then_some(v)
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Token {
    Number(f64),
    /// + - * / ^ %, x for the cross between two numbers, and m for a % that can only be a remainder.
    Sign(char),
    Open,
    Close,
    Constant(f64),
    Func(Func),
    Of,
}
/// What may stand between groups of three digits and cannot be anything else.
fn group(c: char) -> bool {
    matches!(c, '\'' | '’' | '_' | '\u{A0}' | '\u{2009}' | '\u{202F}')
}
/// The words and signs; None as soon as there is something that does not belong in a sum.
fn read(s: &str, comma: bool) -> Option<Vec<Token>> {
    let c: Vec<char> = s.chars().collect();
    let digit = |i: usize| c.get(i).is_some_and(char::is_ascii_digit);
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        if digit(i) || matches!(ch, '.' | ',') && digit(i + 1) {
            let mut n = String::new();
            loop {
                if digit(i) || matches!(c.get(i), Some('.' | ',')) {
                    n.push(c[i]);
                } else if c.get(i).is_some_and(|c| group(*c)) && digit(i + 1) {
                    n.push('\'');
                } else {
                    break;
                }
                i += 1;
            }
            // "0x1F" is a number of programmers, not nought times something.
            if n == "0" && matches!(c.get(i), Some('x' | 'X')) && c.get(i + 1).is_some_and(char::is_ascii_hexdigit) {
                return None;
            }
            out.push(Token::Number(number(&n, comma)?));
            continue;
        }
        i += 1;
        out.push(match ch {
            c if c.is_whitespace() => continue,
            '*' if c.get(i) == Some(&'*') => {
                i += 1;
                Token::Sign('^')
            }
            // "10 % -3": with room on both sides and the sign against its number, this is a remainder and no percentage.
            '%' if i >= 2 && c[i - 2].is_whitespace() && signed_number(&c[i..]) => Token::Sign('m'),
            '+' | '-' | '*' | '/' | '^' | '%' => Token::Sign(ch),
            '×' | '·' => Token::Sign('*'),
            '÷' => Token::Sign('/'),
            '−' | '–' => Token::Sign('-'),
            '(' => Token::Open,
            ')' => Token::Close,
            'π' => Token::Constant(consts::PI),
            '√' => Token::Func(Func::Sqrt),
            a if a.is_ascii_alphabetic() => {
                let from = i - 1;
                while c.get(i).is_some_and(char::is_ascii_alphabetic) {
                    i += 1;
                }
                let word = c[from..i].iter().collect::<String>().to_ascii_lowercase();
                match word.as_str() {
                    "x" => Token::Sign('x'),
                    "of" => Token::Of,
                    "pi" => Token::Constant(consts::PI),
                    "e" => Token::Constant(consts::E),
                    "sqrt" => Token::Func(Func::Sqrt),
                    "sin" => Token::Func(Func::Sin),
                    "cos" => Token::Func(Func::Cos),
                    "tan" => Token::Func(Func::Tan),
                    "ln" => Token::Func(Func::Ln),
                    "abs" => Token::Func(Func::Abs),
                    "round" => Token::Func(Func::Round),
                    "log" => {
                        // "log10(" and "log2(" are names; "log100" is the logarithm of a hundred.
                        let named = |base: &str| {
                            let end = i + base.len();
                            c.get(i..end).is_some_and(|d| d.iter().copied().eq(base.chars())) && c[end..].iter().find(|c| !c.is_whitespace()) == Some(&'(')
                        };
                        let (f, skip) = if named("10") {
                            (Func::Log, 2)
                        } else if named("2") {
                            (Func::Log2, 1)
                        } else {
                            (Func::Log, 0)
                        };
                        i += skip;
                        Token::Func(f)
                    }
                    _ => return None,
                }
            }
            _ => return None,
        });
    }
    Some(out)
}
/// Space, then a sign with its number right behind it.
fn signed_number(rest: &[char]) -> bool {
    let after = rest.iter().position(|c| !c.is_whitespace()).filter(|at| *at > 0);
    after.is_some_and(|at| matches!(rest.get(at), Some('+' | '-' | '−')) && rest.get(at + 1).is_some_and(|c| c.is_ascii_digit() || matches!(c, '(' | '.' | ',')))
}
/// One number as it was typed, with whatever separates its thousands.
fn number(t: &str, comma: bool) -> Option<f64> {
    let (points, commas) = (t.matches('.').count(), t.matches(',').count());
    // Which sign, if any, stands before the decimals; `thousands` is the one of the other two that groups them.
    let (decimal, thousands) = match (points, commas) {
        (0, 0) => (None, '\''),
        (0, 1) => {
            let (whole, part) = t.split_once(',')?;
            // "1,000" is a thousand to some and one to others, and a wrong answer is worse than none.
            if (1..=3).contains(&whole.len()) && !whole.starts_with('0') && part.len() == 3 {
                return None;
            }
            (Some(','), '\'')
        }
        (1, 0) => {
            let (whole, part) = t.split_once('.')?;
            if comma && (1..=3).contains(&whole.len()) && !whole.starts_with('0') && part.len() == 3 {
                return None;
            }
            (Some('.'), '\'')
        }
        (0, _) => (None, ','),
        (_, 0) => (None, '.'),
        // Both: the one that comes last is the decimal sign.
        _ if t.rfind('.') > t.rfind(',') => (Some('.'), ','),
        _ => (Some(','), '.'),
    };
    let (whole, part) = match decimal {
        Some(d) => t.split_once(d)?,
        None => (t, ""),
    };
    if !part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut clean = String::with_capacity(t.len() + 1);
    let groups: Vec<&str> = whole.split([thousands, '\'']).collect();
    // One kind of separator only, a first group of one to three, then threes.
    if groups.len() > 1 {
        let mixed = thousands != '\'' && whole.contains('\'') && whole.contains(thousands);
        let first = groups[0];
        if mixed || !(1..=3).contains(&first.len()) || first.starts_with('0') || groups[1..].iter().any(|g| g.len() != 3) {
            return None;
        }
    }
    for g in groups {
        if !g.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        clean.push_str(g);
    }
    clean.push('.');
    clean.push_str(part);
    clean.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// A value on the way, and whether it stands there as a percentage: then "340 + 20%" means a fifth more.
#[derive(Clone, Copy)]
struct Value {
    v: f64,
    percent: bool,
}
fn plain(v: f64) -> Option<Value> {
    v.is_finite().then_some(Value { v, percent: false })
}
struct Parser<'a> {
    tokens: &'a [Token],
    at: usize,
    depth: usize,
    /// Something was calculated: without this it is only a number.
    worked: bool,
}
impl Parser<'_> {
    fn peek(&self) -> Option<Token> {
        self.tokens.get(self.at).copied()
    }
    fn take(&mut self, t: Token) -> bool {
        let is = self.peek() == Some(t);
        self.at += is as usize;
        is
    }
    fn sum(&mut self) -> Option<Value> {
        let mut a = self.product()?;
        while let Some(Token::Sign(s @ ('+' | '-'))) = self.peek() {
            self.at += 1;
            let b = self.product()?;
            let added = if s == '+' { b.v } else { -b.v };
            let v = if b.percent && !a.percent { a.v * (1.0 + added) } else { a.v + added };
            a = Value { percent: a.percent && b.percent, ..plain(v)? };
            self.worked = true;
        }
        Some(a)
    }
    fn product(&mut self) -> Option<Value> {
        let mut a = self.signed()?;
        loop {
            let s = match self.peek() {
                Some(Token::Sign(s @ ('*' | '/' | '%' | 'x' | 'm'))) => {
                    self.at += 1;
                    s
                }
                // "2pi", "3(4+1)".
                Some(Token::Open | Token::Func(_)) => '*',
                // Not before e: "2e" is more likely the start of something else.
                Some(Token::Constant(c)) if c == consts::PI => '*',
                _ => return Some(a),
            };
            let b = self.signed()?;
            a = plain(match s {
                '/' => a.v / b.v,
                '%' | 'm' => a.v % b.v,
                _ => a.v * b.v,
            })?;
            self.worked = true;
        }
    }
    /// With its signs before it: "-2^2" is minus four.
    fn signed(&mut self) -> Option<Value> {
        // Every way back into the parser comes through here.
        self.depth += 1;
        if self.depth > DEEPEST {
            return None;
        }
        let mut minus = false;
        while let Some(Token::Sign(s @ ('+' | '-'))) = self.peek() {
            minus ^= s == '-';
            self.at += 1;
        }
        let mut a = self.power()?;
        if minus {
            a.v = -a.v;
        }
        self.depth -= 1;
        Some(a)
    }
    fn power(&mut self) -> Option<Value> {
        let mut a = self.postfix()?;
        if self.take(Token::Sign('^')) {
            let b = self.signed()?;
            a = plain(a.v.powf(b.v))?;
            self.worked = true;
        }
        Some(a)
    }
    fn postfix(&mut self) -> Option<Value> {
        let mut a = self.primary()?;
        while self.peek() == Some(Token::Sign('%')) {
            // With something to divide by behind it, this is the remainder of a division.
            if matches!(self.tokens.get(self.at + 1), Some(Token::Number(_) | Token::Open | Token::Constant(_) | Token::Func(_))) {
                break;
            }
            self.at += 1;
            a = Value { percent: true, v: a.v / 100.0 };
        }
        if a.percent && self.take(Token::Of) {
            let b = self.signed()?;
            a = plain(a.v * b.v)?;
            self.worked = true;
        }
        Some(a)
    }
    fn primary(&mut self) -> Option<Value> {
        let t = self.peek()?;
        self.at += 1;
        match t {
            Token::Number(v) | Token::Constant(v) => plain(v),
            Token::Open => {
                let inside = self.sum()?;
                // What is still open at the end is closed there.
                if !self.take(Token::Close) && self.at < self.tokens.len() {
                    return None;
                }
                // "(10% + 10%) of 340". Elsewhere what stood in brackets is a number like any other.
                if inside.percent && self.take(Token::Of) {
                    let b = self.signed()?;
                    self.worked = true;
                    return plain(inside.v * b.v);
                }
                plain(inside.v)
            }
            Token::Func(f) => {
                // With brackets the function ends at them ("sqrt(16)^2"), without them it takes what comes ("sqrt 4^2").
                let x = if self.peek() == Some(Token::Open) {
                    self.depth += 1;
                    let x = if self.depth > DEEPEST { None } else { self.primary() }?;
                    self.depth -= 1;
                    x
                } else {
                    self.signed()?
                };
                self.worked = true;
                plain(f.of(x.v)?)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    fn eval(s: &str) -> Option<f64> {
        super::eval(s, false)
    }
    #[test]
    fn a_point_may_part_the_thousands_where_a_comma_is_before_the_decimals() {
        assert_eq!((super::eval("1.500+200", true), super::eval("1.500+200", false)), (None, Some(201.5)));
        assert_eq!((super::eval("1.5+200", true), super::eval("0.125+1", true)), (Some(201.5), Some(1.125)));
        assert_eq!(super::eval("1.500,5+1", true), Some(1501.5));
    }

    fn is(sum: &str, want: f64) {
        let got = eval(sum);
        assert!(got.is_some_and(|v| (v - want).abs() <= 1e-9 * want.abs().max(1.0)), "{sum}: {got:?}, not {want}");
    }
    fn none(sums: &[&str]) {
        for s in sums {
            assert_eq!(eval(s), None, "{s:?}");
        }
    }

    #[test]
    fn the_signs_and_their_order() {
        is("1+2*3", 7.0);
        is("(1+2)*3", 9.0);
        is("10-4-3", 3.0);
        is("100/5/2", 10.0);
        is("2^3^2", 512.0);
        is("2**10", 1024.0);
        is("-2^2", -4.0);
        is("(-2)^2", 4.0);
        is("2^-2", 0.25);
        is("--3+1", 4.0);
        is("2*-3", -6.0);
        is("10 % 3", 1.0);
        is("10%3", 1.0);
        is("10 % (2+2)", 2.0);
        is("10 % -3", 1.0);
        is("10 % +3", 1.0);
        is("10% - 3", -2.9);
        is("10 % - 3", -2.9);
        is("6×7", 42.0);
        is("84÷2", 42.0);
        is("50−8", 42.0);
        is("3 x 4", 12.0);
        is("1920x1080", 2_073_600.0);
        is("3X(2+1)", 9.0);
        is("2+2=", 4.0);
        is("  7\t*\n6  ", 42.0);
    }
    #[test]
    fn percentages() {
        is("20% of 340", 68.0);
        is("340 + 20%", 408.0);
        is("340 - 20%", 272.0);
        is("340+20%+10%", 448.8);
        is("340 + 20% - 5", 403.0);
        is("20% of 340 + 2", 70.0);
        is("20% of (300+40)", 68.0);
        is("10% of 20% of 1000", 20.0);
        is("200*10%", 20.0);
        is("50%*50%", 0.25);
        is("10% + 20%", 0.3);
        is("100 + -10%", 90.0);
        is("100 + (10%)", 100.1);
        is("340 + 20% -5", 403.0);
        is("(20%) of 340", 68.0);
        is("(10% + 10%) of 340", 68.0);
    }
    #[test]
    fn functions_and_constants() {
        is("sqrt(16)", 4.0);
        is("sqrt 16 + 9", 13.0);
        is("√2*√2", 2.0);
        is("sqrt(16)^2", 16.0);
        is("sqrt 4^2", 4.0);
        is("2sqrt(9)", 6.0);
        is("sin(30)", 0.5);
        is("cos 60", 0.5);
        is("tan(45)", 1.0);
        is("sin(180)", 0.0);
        is("cos(90)", 0.0);
        is("sin(-30)", -0.5);
        is("sin(3600030)", 0.5);
        is("ln(e)", 1.0);
        is("log(1000)", 3.0);
        is("log 100", 2.0);
        is("log10(1000)", 3.0);
        is("log2(8)", 3.0);
        is("abs(-7)", 7.0);
        is("abs -7", 7.0);
        is("round(2.5)", 3.0);
        is("ROUND(-2.5)", -3.0);
        is("2pi", 2.0 * consts::PI);
        is("2 * π", 2.0 * consts::PI);
        is("e^2", consts::E * consts::E);
        is("(2)(3)", 6.0);
        is("SQRT(sqrt(256))", 4.0);
    }
    #[test]
    fn open_brackets_at_the_end_are_forgiven() {
        is("(2+3", 5.0);
        is("2*(3+4", 14.0);
        is("sqrt((1+3", 2.0);
        none(&["2+3)", "(2+3))", ")(", "(", "((", "()", "2+(", "sqrt(", "(2 3"]);
    }
    #[test]
    fn decimals_and_thousands() {
        is("3.5+1", 4.5);
        is("3,5+1", 4.5);
        is(".5*4", 2.0);
        is(",5*4", 2.0);
        is("5.*2", 10.0);
        is("1.000+1", 2.0);
        is("0,125*8", 1.0);
        is("1234,567+0", 1234.567);
        is("1,000,000+1", 1_000_001.0);
        is("1.000.000*2", 2_000_000.0);
        is("1,234.5+0", 1234.5);
        is("1.234,5+0", 1234.5);
        is("1'000'000/2", 500_000.0);
        is("1_000+1", 1001.0);
        is("1\u{A0}234,5+1\u{202F}000", 2234.5);
        is("1,000.000+1", 1001.0);
        // The apostrophes have said what groups, so the comma is the decimal sign.
        is("1'000,000+1", 1001.0);
        // A comma with three digits after it can be read either way.
        none(&["1,000+1", "2*12,500", "999,999-1"]);
        none(&["192.168.1.1", "1,00,000+1", "1.2.3+1", "0,000,000+1", "1,234.567,8+1", "1.000,000.5+1", "1'00+1", "1 000+1", "12 34+1", "1,,5+1", "1..5+1"]);
    }
    #[test]
    fn a_number_or_a_word_is_no_sum() {
        none(&["", " ", "=", "5", "-5", "+5", "(5)", "5%", "3.5", "1,000,000", "1.000,5", "pi", "e", "-pi", "π", "word", "x", "of", "%", "+", "-"]);
    }
    #[test]
    fn what_is_not_a_sum() {
        none(&[
            "2+",
            "*2",
            "2**",
            "2+*3",
            "2 3",
            "7-zip",
            "1e5+1",
            "2e",
            "3x",
            "x3",
            "0x1F",
            "0x10",
            "20 of 340",
            "20% of",
            "of 340",
            "sqrt",
            "sqrt()",
            "foo(2)",
            "sinx",
            "2+a",
            "1:30+1",
            "5!",
            "a+b",
            "c++",
            "2+2==4",
            "3pie",
            "100 USD + 1",
            "2,5 km",
        ]);
    }
    #[test]
    fn never_infinity_or_nan() {
        none(&[
            "1/0",
            "-1/0",
            "0/0",
            "5%0",
            "sqrt(-1)",
            "ln(0)",
            "ln(-1)",
            "log(0)",
            "tan(90)",
            "tan(270)",
            "tan(-90)",
            "10^1000",
            "9^9^9",
            "(-8)^(1/3)",
            "1/(1/0)",
            "0^-1",
            "10^308*10",
        ]);
        let huge = format!("{}+1", "9".repeat(400));
        assert_eq!(eval(&huge), None);
    }
    #[test]
    fn depth_and_length_are_bounded() {
        is(&format!("{}1+1", "(".repeat(30)), 2.0);
        assert_eq!(eval(&format!("{}1+1", "(".repeat(100))), None);
        assert_eq!(eval(&format!("{}1", "sqrt ".repeat(90))), None);
        assert_eq!(eval(&format!("{}1", "sqrt(".repeat(90))), None);
        assert_eq!(eval(&format!("2{}", "^2".repeat(200))), None);
        is(&format!("{}1+1", "-".repeat(400)), 2.0);
        is(&format!("1{}", "+1".repeat(200)), 201.0);
        assert_eq!(eval(&format!("1{}", "+1".repeat(300))), None);
        assert_eq!(eval(&"(".repeat(1_000_000)), None);
    }
    #[test]
    fn written_as_a_person_would() {
        for (v, s) in [
            (4.0, "4"),
            (-0.0, "0"),
            (0.1 + 0.2, "0.3"),
            (1.0 / 3.0, "0.3333333333"),
            (2.0 / 3.0, "0.6666666667"),
            (-12.5, "-12.5"),
            (1e14, "100000000000000"),
            (1e15, "1e15"),
            (123_456_789_012.0, "123456789012"),
            (121_932_009_755.0, "121932009755"),
            (12_345_678_901.5, "12345678901.5"),
            (-12_345_678_901_234.56, "-12345678901234.6"),
            (999_999_999_999_999.9, "1e15"),
            (100_000.1 + 0.2, "100000.3"),
            (1.5e21, "1.5e21"),
            (-2.5e-12, "-2.5e-12"),
            (1e-9, "0.000000001"),
            (9.999_999_999_9, "10"),
            (f64::MAX, "1.797693135e308"),
            (f64::MIN_POSITIVE, "2.225073859e-308"),
            (f64::INFINITY, ""),
            (f64::NAN, ""),
        ] {
            assert_eq!(show(v), s, "{v:e}");
        }
    }
    #[test]
    fn a_large_number_is_not_rounded_off() {
        assert_eq!(show(eval("1234567*98765").unwrap()), "121932009755");
        assert_eq!(show(eval("123456789012+1").unwrap()), "123456789013");
    }
    #[test]
    fn a_number_alone_and_the_comma() {
        assert_eq!((super::value("5", false), super::value("-2,5", true), super::value("2*3", false)), (Some(5.0), Some(-2.5), Some(6.0)));
        assert_eq!((super::value("1,000", false), super::value("1.500", true), super::value("five", false), super::value("", false)), (None, None, None, None));
        assert_eq!((shown(2.5, true), shown(2.5, false), shown(1.5e21, true)), ("2,5".into(), "2.5".into(), "1,5e21".into()));
    }
    #[test]
    fn whole_numbers_over_a_range() {
        for a in -60i32..60 {
            for b in -60i32..60 {
                is(&format!("{a}+{b}"), f64::from(a + b));
                is(&format!("{a} - {b}"), f64::from(a - b));
                is(&format!("{a}*({b})"), f64::from(a * b));
                if b != 0 {
                    is(&format!("{a}/{b}*{b}"), f64::from(a));
                    is(&format!("{a} % {}", b.abs()), f64::from(a % b.abs()));
                }
                assert_eq!(show(eval(&format!("{a}*{b}")).unwrap()), (a * b).to_string());
            }
        }
    }
    #[test]
    fn nonsense_never_panics_and_is_always_finite() {
        let bits = [
            "1", "0", "9", ".", ",", "'", " ", "\u{A0}", "+", "-", "*", "/", "^", "%", "(", ")", "x", "of", "sqrt", "sin", "tan", "log", "log10", "ln", "abs", "round", "pi", "e",
            "=", "×", "÷", "−", "√", "π", "é", "😀", "\u{0}",
        ];
        let mut x = 0xdead_beef_cafe_f00du64;
        let mut roll = |n: usize| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x % n as u64) as usize
        };
        let mut found = 0;
        for _ in 0..200_000 {
            let s: String = (0..roll(14)).map(|_| bits[roll(bits.len())]).collect();
            if let Some(v) = eval(&s) {
                assert!(v.is_finite(), "{s}: {v}");
                assert!(!show(v).is_empty() && show(v) != "-0", "{s}");
                found += 1;
            }
        }
        assert!(found > 100, "{found}");
    }
    #[test]
    fn whatever_is_typed_as_a_sum_is_answered_with_a_number_or_not_at_all() {
        use crate::base::chaos::Dice;
        let parts = [
            "1",
            "2",
            "0",
            "4",
            "7",
            "25",
            "2+",
            "3*",
            "-1",
            "3.5",
            "1,000",
            "99999999999",
            "+",
            "-",
            "*",
            "/",
            "^",
            "(",
            ")",
            "%",
            "!",
            "sqrt",
            "pi",
            "e",
            "x",
            "of",
            "mod",
            "=",
            ".",
            ",",
            "k",
            "°",
            "÷",
            "×",
        ];
        let mut d = Dice::new(17);
        let mut answered = 0;
        for round in 0..20_000 {
            let text = d.words(&parts, 14);
            let comma = round % 2 == 0;
            let _ = value(&text, comma);
            let Some(v) = super::eval(&text, comma) else { continue };
            answered += 1;
            assert!(v.is_finite(), "{text:?} gave {v}");
            // What is shown can be typed again, and is what was meant to nine figures. Only the very large and the very small are
            // shown with a power of ten, which is not typed.
            if shown(v, comma).contains('e') {
                assert!(v.abs() >= 1e12 || v.abs() < 1e-6, "{text:?}: {v} is shown as {:?}", shown(v, comma));
                continue;
            }
            let again = value(&shown(v, comma), comma).unwrap_or_else(|| panic!("{text:?} gave {v}, shown as {:?}", shown(v, comma)));
            assert!((again - v).abs() <= v.abs() * 1e-8 + 1e-9, "{text:?}: {v} came back as {again}");
        }
        assert!(answered > 100, "{answered}");
        // Deep nesting is refused and does not overflow.
        assert_eq!(super::eval(&("(".repeat(5000) + "1+1" + &")".repeat(5000)), false), None);
    }
}
