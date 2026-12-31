//! `as.character()` of a number. R can leave this work for later and save the
//! number, so the reader has to write it like R.

/// The text of a number other than `NA`, or `None` where R may choose another
/// one. `scipen` is the option of R that favours `100000` over `1e+05`.
///
/// R rounds the number to 15 digits, counts those that are left without the
/// zeros at the end, and writes the number with that many. It rounds with an
/// error, so close to a half the count can be the one of the number rounded the
/// other way. The width of the doubt was measured on 10 million numbers close to
/// a half, with R 3.6, 4.4 and 4.6 on x86-64: at most 9e-20 of the number, and
/// 9e-17 when the exponent is one of the eleven below.
pub fn text(x: f64, scipen: i32) -> Option<String> {
    if x.is_nan() {
        return Some("NaN".into());
    }
    if x.is_infinite() {
        return Some(if x > 0.0 { "Inf" } else { "-Inf" }.into());
    }
    let exact = format!("{:.33e}", x.abs());
    let (digits, exponent) = parts(&exact)?;
    let doubt = match exponent {
        -13..=-9 | 36..=41 => 1.2e-16,
        _ => 1e-18,
    };
    let (kept, rest) = digits.split_at_checked(16)?;
    let kept: u64 = kept.replace('.', "").parse().ok()?;
    let rest: f64 = format!("0.{rest}").parse().ok()?;
    let text = |rounded| write(x, rounded, exponent, scipen);
    // In units of the last digit kept.
    let is_doubtful = (rest - 0.5).abs() <= doubt * kept as f64;
    if is_doubtful && text(kept) != text(kept + 1) {
        return None;
    }
    text(if rest < 0.5 { kept } else { kept + 1 })
}

/// Writes `x` with the digits of `rounded`, its first 15, but the zeros at the
/// end.
fn write(x: f64, mut rounded: u64, mut exponent: i32, scipen: i32) -> Option<String> {
    if rounded == 1_000_000_000_000_000 {
        exponent += 1;
    }
    let mut count = 15;
    while count > 1 && rounded.is_multiple_of(10) {
        rounded /= 10;
        count -= 1;
    }
    let sign = if x < 0.0 { "-" } else { "" }; // R writes -0 as "0"
    let x = x.abs();
    let scientific = format!("{x:.*e}", count - 1);
    let (digits, e) = parts(&scientific)?;
    let e_sign = if e < 0 { '-' } else { '+' };
    let scientific = format!("{sign}{digits}e{e_sign}{:02}", e.abs());

    let decimals = (count as i32 - 1 - exponent).max(0);
    let point = i32::from(decimals > 0);
    let width = sign.len() as i32 + exponent.max(0) + 1 + point + decimals;
    let fixed = format!("{sign}{x:.*}", decimals as usize);
    // A huge `scipen` overflows in R as well, and then favours `1e+05`.
    let longest = (scientific.len() as i32).wrapping_add(scipen);
    if fixed.len() as i32 > longest {
        return Some(scientific);
    }
    // Just under a power of ten there is one digit less than in the rounded
    // number, and R does not always count the same.
    (fixed.len() as i32 == width).then_some(fixed)
}

/// The digits and the exponent of a number written like `1.5e-7`.
fn parts(text: &str) -> Option<(&str, i32)> {
    let (digits, exponent) = text.split_once('e')?;
    Some((digits, exponent.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(scipen: i32, numbers: &[(f64, &str)]) {
        for &(x, expected) in numbers {
            assert_eq!(text(x, scipen).as_deref(), Some(expected), "{x:e}");
        }
    }

    /// What R 4.6 gives.
    #[test]
    fn numbers_are_written_like_r() {
        check(
            0,
            &[
                (0.0, "0"),
                (-0.0, "0"),
                (100_000.0, "1e+05"),
                (123_456.0, "123456"),
                (0.1 + 0.2, "0.3"),
                (-2.25, "-2.25"),
                (1e-20, "1e-20"),
                (0.0001, "1e-04"),
                (1e15, "1e+15"),
                (1_234_567_890_123_455.0, "1234567890123455"),
                (5e-324, "4.94065645841247e-324"),
                (f64::NEG_INFINITY, "-Inf"),
            ],
        );
        check(-9, &[(0.0, "0e+00"), (-0.0, "0e+00"), (12.5, "1.25e+01")]);
        check(
            20,
            &[
                (1e15, "1000000000000000"),
                (1e-20, "0.00000000000000000001"),
            ],
        );
        check(i32::MIN, &[(1.0, "1e+00")]);
        check(i32::MAX, &[(1.0, "1e+00")]);
        check(i32::MAX - 5, &[(1e5, "100000"), (123_456.0, "1.23456e+05")]);
    }

    /// R rounds all these the other way: the first one is 80472.147739948, and
    /// the last one 1e+37.
    #[test]
    fn doubtful_numbers_have_no_text() {
        for x in [
            80472.14773994805,
            1598550.433646505,
            1.897_096_282_167_995e-13,
            3.352_182_799_475_205e-9,
            1.926_169_324_835_294_9e37,
            9.354_966_695_117_705e41,
            9.999_999_999_999_995e36,
        ] {
            assert_eq!(text(x, 0), None, "{x:e}");
        }
    }

    /// R writes 9999999999999996, but puts a space before 1e24.
    #[test]
    fn numbers_just_under_a_power_of_ten_can_have_no_text() {
        for (x, scientific, longest) in
            [(9_999_999_999_999_996.0, "1e+16", 10), (1e24, "1e+24", 18)]
        {
            assert_eq!(text(x, longest).as_deref(), Some(scientific));
            for scipen in [longest + 1, 100] {
                assert_eq!(text(x, scipen), None);
            }
        }
    }
}
