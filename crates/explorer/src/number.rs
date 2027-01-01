//! Numbers, written like `format()`.
//!
//! R gives each number of a column as many digits as it needs, up to 7, and the
//! whole column as many decimals as the number that needs the most. It then
//! takes the scientific notation if it is shorter.

/// What `options(digits = 7)` and `as.character()` keep of a number.
pub const SHOWN: usize = 7;
pub const PRECISE: usize = 15;

/// How all the numbers of a column are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumberFormat {
    Fixed { decimals: usize },
    Scientific { decimals: usize },
}

impl NumberFormat {
    /// The format that R chooses for these numbers together.
    pub fn of(numbers: impl IntoIterator<Item = f64>, digits: usize) -> Self {
        let mut widest = Widest::default();
        for x in numbers {
            if x.is_finite() {
                widest.add(x, significant(x, digits));
            }
        }
        widest.format()
    }

    pub fn write(self, x: f64) -> String {
        if is_na(x) {
            return "NA".into();
        }
        if x.is_nan() {
            return "NaN".into();
        }
        if x.is_infinite() {
            return if x > 0.0 { "Inf" } else { "-Inf" }.into();
        }
        let x = if x == 0.0 { 0.0 } else { x }; // R writes -0 as 0
        match self {
            NumberFormat::Fixed { decimals } => format!("{x:.decimals$}"),
            NumberFormat::Scientific { decimals } => with_r_exponent(&format!("{x:.decimals$e}")),
        }
    }
}

/// Whether a double is `NA` and not `NaN`.
pub fn is_na(x: f64) -> bool {
    x.is_nan() && x.to_bits() & 0xffff_ffff == 1954
}

/// One number alone, with at most this many digits.
pub fn alone(x: f64, digits: usize) -> String {
    NumberFormat::of([x], digits).write(x)
}

/// All the digits that tell a number from its neighbours, and no more.
pub fn exact(x: f64) -> String {
    if !x.is_finite() || x == 0.0 {
        return alone(x, SHOWN);
    }
    let scientific = format!("{x:e}");
    let (_, exponent) = parts(&scientific);
    if (-5..15).contains(&exponent) {
        return x.to_string();
    }
    with_r_exponent(&scientific)
}

/// The digits that a number needs: `1.5e-7` has an exponent of -7 and a count
/// of 2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Significant {
    exponent: i32,
    count: i32,
}

fn significant(x: f64, digits: usize) -> Significant {
    quick(x.abs(), digits).unwrap_or_else(|| {
        let text = format!("{:.*e}", digits - 1, x.abs());
        let (digits, exponent) = parts(&text);
        let kept = digits.trim_end_matches('0');
        let count = kept.bytes().filter(u8::is_ascii_digit).count().max(1);
        Significant {
            exponent,
            count: count as i32,
        }
    })
}

/// The same in a few operations, or `None` when they are not precise enough.
fn quick(x: f64, digits: usize) -> Option<Significant> {
    /// Far more than the error of one multiplication of numbers below 1e7.
    const DOUBT: f64 = 1e-6;
    if digits != SHOWN || x == 0.0 {
        return None;
    }
    let exponent = x.log10().floor() as i32;
    let scale = SHOWN as i32 - 1 - exponent;
    // Powers of ten up to 22 are exact.
    let scaled = match scale {
        0..=22 => x * 10f64.powi(scale),
        -22..0 => x / 10f64.powi(-scale),
        _ => return None,
    };
    let rounded = scaled.round();
    let is_doubtful = ((scaled - scaled.floor()) - 0.5).abs() < DOUBT;
    if is_doubtful || !(1e6..1e7).contains(&rounded) {
        return None;
    }
    let mut kept = rounded as u32;
    let mut count = SHOWN as i32;
    while kept.is_multiple_of(10) {
        kept /= 10;
        count -= 1;
    }
    Some(Significant { exponent, count })
}

/// What the numbers of a column need, each in its own way.
#[derive(Debug, Default)]
struct Widest {
    /// Characters before the decimal point, with the sign.
    left: i32,
    decimals: i32,
    is_negative: bool,
    count: i32,
    has_long_exponent: bool,
}

impl Widest {
    fn add(&mut self, x: f64, needs: Significant) {
        let Significant { exponent, count } = needs;
        let sign = i32::from(x < 0.0);
        self.left = self.left.max(exponent.max(0) + 1 + sign);
        self.decimals = self.decimals.max(count - 1 - exponent);
        self.is_negative |= x < 0.0;
        self.count = self.count.max(count);
        self.has_long_exponent |= exponent.abs() >= 100;
    }

    fn format(&self) -> NumberFormat {
        let with_point = |decimals| if decimals > 0 { decimals + 1 } else { 0 };
        let more = self.count - 1;
        let exponent = if self.has_long_exponent { 5 } else { 4 };
        let scientific = i32::from(self.is_negative) + 1 + with_point(more) + exponent;
        if self.left + with_point(self.decimals) <= scientific {
            let decimals = self.decimals as usize;
            return NumberFormat::Fixed { decimals };
        }
        let decimals = more as usize;
        NumberFormat::Scientific { decimals }
    }
}

/// The digits and the exponent of a number written like `1.5e-7`.
fn parts(text: &str) -> (&str, i32) {
    let (digits, exponent) = text.split_once('e').unwrap_or((text, "0"));
    (digits, exponent.parse().unwrap_or(0))
}

/// From `1.5e-7` to `1.5e-07`.
fn with_r_exponent(text: &str) -> String {
    let (digits, exponent) = parts(text);
    let sign = if exponent < 0 { '-' } else { '+' };
    format!("{digits}e{sign}{:02}", exponent.abs())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Numbers of all sizes, always the same ones.
    fn numbers() -> impl Iterator<Item = f64> {
        (0..200_000_u64).map(|i| {
            let random = (i + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            let digits = 10_u64.pow((random % 9) as u32 + 1);
            let scale = (random >> 40) % 40;
            (random % digits) as f64 * 10f64.powi(scale as i32 - 20)
        })
    }

    #[test]
    fn the_quick_way_gives_the_same_digits() {
        let mut count = 0;
        for x in numbers() {
            let Some(quick) = quick(x, SHOWN) else {
                continue;
            };
            let text = format!("{x:.6e}");
            let (digits, exponent) = parts(&text);
            let kept = digits.trim_end_matches('0').trim_end_matches('.');
            let expected = Significant {
                exponent,
                count: kept.bytes().filter(u8::is_ascii_digit).count() as i32,
            };
            assert_eq!(quick, expected, "{x:e}");
            count += 1;
        }
        assert!(count > 150_000, "only {count} numbers");
    }

    #[test]
    fn exact_numbers_can_be_read_again() {
        for x in numbers().chain([f64::MAX, f64::MIN_POSITIVE, 5e-324, -0.1]) {
            assert_eq!(exact(x).parse(), Ok(x));
        }
        let texts = [0.1 + 0.2, 1e14, 1e15, 1e-5, 1.5e-6].map(exact);
        let expected = [
            "0.30000000000000004",
            "100000000000000",
            "1e+15",
            "0.00001",
            "1.5e-06",
        ];
        assert_eq!(texts, expected);
    }
}
