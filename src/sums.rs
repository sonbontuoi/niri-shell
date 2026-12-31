const DEEPEST: usize = 48;
const DIGITS: i32 = 12;

struct Sum<'a> {
    rest: &'a str,
    steps: usize,
    depth: usize,
}

#[derive(Clone, Copy)]
struct Part {
    value: f64,
    percent: bool,
}

pub fn answer(text: &str) -> Option<String> {
    let text = text.trim();
    let mut sum = Sum { rest: text.strip_prefix('=').unwrap_or(text), steps: 0, depth: 0 };
    let value = sum.terms()?.value;
    (sum.peek().is_none() && sum.steps > 0 && value.is_finite()).then(|| written(value))
}

fn written(value: f64) -> String {
    if value == 0.0 {
        return "0".into();
    }
    let size = value.abs().log10().floor() as i32;
    if !(-9..15).contains(&size) {
        return format!("{value:e}");
    }
    let places = (DIGITS - 1 - size).max(0) as usize;
    let text = format!("{value:.places$}");
    if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').into() } else { text }
}

impl Sum<'_> {
    fn peek(&mut self) -> Option<char> {
        self.rest = self.rest.trim_start();
        self.rest.chars().next()
    }

    fn take(&mut self, wanted: &str) -> Option<char> {
        let next = self.peek().filter(|next| wanted.contains(*next))?;
        self.rest = &self.rest[next.len_utf8()..];
        Some(next)
    }

    fn word(&mut self, wanted: &str) -> bool {
        self.peek();
        let after = self.rest.strip_prefix(wanted);
        self.rest = after.unwrap_or(self.rest);
        after.is_some()
    }

    fn deeper<T>(&mut self, work: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
        self.depth += 1;
        let done = if self.depth < DEEPEST { work(self) } else { None };
        self.depth -= 1;
        done
    }

    fn terms(&mut self) -> Option<Part> {
        let mut total = self.products()?;
        while let Some(sign) = self.take("+-−") {
            let right = self.products()?;
            let right = if right.percent { total.value * right.value } else { right.value };
            total = Part { value: total.value + if sign == '+' { right } else { -right }, percent: false };
            self.steps += 1;
        }
        Some(total)
    }

    fn products(&mut self) -> Option<Part> {
        let mut total = self.signed()?;
        loop {
            let sign = match self.take("*×·xX/÷%") {
                Some(sign) => sign,
                None if self.starts_a_group() => '*',
                None => return Some(total),
            };
            let right = self.signed()?.value;
            let value = match sign {
                '/' | '÷' => total.value / right,
                '%' => total.value % right,
                _ => total.value * right,
            };
            total = Part { value, percent: false };
            self.steps += 1;
        }
    }

    fn starts_a_group(&mut self) -> bool {
        self.peek().is_some_and(|next| "(√".contains(next)) || self.rest.starts_with("sqrt")
    }

    fn signed(&mut self) -> Option<Part> {
        let mut minus = false;
        while let Some(sign) = self.take("+-−") {
            minus ^= sign != '+';
        }
        let part = self.deeper(Self::power)?;
        Some(Part { value: if minus { -part.value } else { part.value }, ..part })
    }

    fn power(&mut self) -> Option<Part> {
        let mut value = self.atom()?;
        if self.take("^").is_some() {
            value = value.powf(self.signed()?.value);
            self.steps += 1;
        }
        let percent = self.peek() == Some('%') && !self.is_remainder();
        if percent {
            self.take("%");
            self.steps += 1;
            value /= 100.0;
        }
        Some(Part { value, percent })
    }

    fn is_remainder(&self) -> bool {
        let after = self.rest[1..].trim_start().chars().next();
        after.is_some_and(|next| next.is_ascii_digit() || ".(√ps".contains(next))
    }

    fn atom(&mut self) -> Option<f64> {
        if self.take("(").is_some() {
            let inside = self.deeper(Self::terms)?.value;
            return self.take(")").map(|_| inside);
        }
        if self.take("√").is_some() || self.word("sqrt") {
            self.steps += 1;
            return self.deeper(Self::atom).map(f64::sqrt);
        }
        if self.word("pi") {
            return Some(std::f64::consts::PI);
        }
        self.peek();
        let end = self.rest.find(|c: char| !c.is_ascii_digit() && !".,".contains(c)).unwrap_or(self.rest.len());
        let (number, rest) = self.rest.split_at(end);
        self.rest = rest;
        number.replace(',', ".").parse().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn says(sum: &str) -> String {
        answer(sum).unwrap_or_else(|| "-".into())
    }

    #[test]
    fn it_reckons_like_a_pocket_calculator() {
        assert_eq!(says("11 * 8"), "88");
        assert_eq!(says("2+3*4"), "14");
        assert_eq!(says("(2+3)*4"), "20");
        assert_eq!(says("-3 + 5"), "2");
        assert_eq!(says("2^3^2"), "512");
        assert_eq!(says("10/4"), "2.5");
        assert_eq!(says("0.1+0.2"), "0.3");
        assert_eq!(says("7 % 4"), "3");
        assert_eq!(says("200 + 10%"), "220");
        assert_eq!(says("200 * 10%"), "20");
        assert_eq!(says("11 x 8"), "88");
        assert_eq!(says("11 × 8 ÷ 4"), "22");
        assert_eq!(says("1,5 * 2"), "3");
        assert_eq!(says("1000000*1000"), "1000000000");
        assert_eq!(says("sqrt(16) + 1"), "5");
        assert_eq!(says("2(3+4)"), "14");
        assert_eq!(says("=5*5"), "25");
    }

    #[test]
    fn plain_words_and_halves_are_not_sums() {
        for text in ["", "fire", "7zip", "42", "11 *", "3 +", "(2+3", "5/0", "2 3", "x", "1.2.3 + 1", "-5", "a+b"] {
            assert_eq!(says(text), "-", "{text}");
        }
    }

    #[test]
    fn a_very_deep_sum_does_not_bring_the_shell_down() {
        assert_eq!(answer(&format!("{}1+1", "(".repeat(100_000))), None);
        assert_eq!(says(&format!("{}1+1", "-".repeat(100_000))), "2");
        assert_eq!(answer(&"2^".repeat(100_000)), None);
    }
}
