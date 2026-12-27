//! Графики функций и геометрические фигуры в формате SVG.

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
    x: f64,
    depth: u32,
}

impl Parser<'_> {
    fn peek(&mut self) -> u8 {
        while self.s.get(self.i) == Some(&b' ') {
            self.i += 1;
        }
        *self.s.get(self.i).unwrap_or(&0)
    }

    fn eat(&mut self, c: u8) -> bool {
        let found = self.peek() == c;
        if found {
            self.i += 1;
        }
        found
    }

    fn expr(&mut self) -> Result<f64, String> {
        let mut v = self.term()?;
        loop {
            if self.eat(b'+') {
                v += self.term()?;
            } else if self.eat(b'-') {
                v -= self.term()?;
            } else {
                return Ok(v);
            }
        }
    }

    fn term(&mut self) -> Result<f64, String> {
        let mut v = self.unary()?;
        loop {
            if self.eat(b'*') {
                v *= self.unary()?;
            } else if self.eat(b'/') {
                v /= self.unary()?;
            } else {
                return Ok(v);
            }
        }
    }

    fn unary(&mut self) -> Result<f64, String> {
        self.depth += 1;
        if self.depth > 100 {
            return Err("Слишком сложное выражение".into());
        }
        let v = if self.eat(b'-') {
            -self.unary()?
        } else {
            let base = self.atom()?;
            if self.eat(b'^') {
                base.powf(self.unary()?)
            } else {
                base
            }
        };
        self.depth -= 1;
        Ok(v)
    }

    fn atom(&mut self) -> Result<f64, String> {
        if self.eat(b'(') {
            let v = self.expr()?;
            return if self.eat(b')') {
                Ok(v)
            } else {
                Err("Ожидается )".into())
            };
        }
        let c = self.peek();
        let start = self.i;
        let digits = c.is_ascii_digit() || c == b'.';
        while self.s.get(self.i).is_some_and(|&c| {
            if digits {
                c.is_ascii_digit() || c == b'.'
            } else {
                c.is_ascii_alphabetic()
            }
        }) {
            self.i += 1;
        }
        let word =
            std::str::from_utf8(&self.s[start..self.i]).map_err(|_| "Недопустимый символ")?;
        if digits {
            return word.parse().map_err(|_| format!("Неверное число: {word}"));
        }
        let f: fn(f64) -> f64 = match word {
            "x" => return Ok(self.x),
            "pi" => return Ok(std::f64::consts::PI),
            "e" => return Ok(std::f64::consts::E),
            "sin" => f64::sin,
            "cos" => f64::cos,
            "tan" => f64::tan,
            "sqrt" => f64::sqrt,
            "abs" => f64::abs,
            "ln" => f64::ln,
            "log" => f64::log10,
            "exp" => f64::exp,
            _ => return Err(format!("Неизвестное имя в выражении: {word}")),
        };
        if self.peek() != b'(' {
            return Err(format!("После {word} нужна скобка"));
        }
        Ok(f(self.atom()?))
    }
}

pub fn eval(src: &str, x: f64) -> Result<f64, String> {
    let mut p = Parser {
        s: src.as_bytes(),
        i: 0,
        x,
        depth: 0,
    };
    let v = p.expr()?;
    if p.peek() != 0 {
        return Err("Лишние символы в выражении".into());
    }
    Ok(v)
}

fn sx(x: f64) -> f64 {
    200.0 + x * 20.0
}
fn sy(y: f64) -> f64 {
    200.0 - y * 20.0
}

/// Каждая строка: `y = выражение`, `circle x y r`, `line x1 y1 x2 y2` или `polygon x1 y1 x2 y2 x3 y3`.
pub fn render(spec: &str) -> Result<String, String> {
    if spec.len() > 2000 {
        return Err("Слишком длинное описание".into());
    }
    let mut svg = String::from(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 400" fill="none">"#,
    );
    for i in -10..=10 {
        let p = sx(f64::from(i));
        let w = if i == 0 { 1.5 } else { 0.3 };
        svg += &format!(
            r##"<path d="M{p} 0V400M0 {p}H400" stroke="#6F6E5E" stroke-width="{w}" opacity="0.5"/>"##
        );
    }
    let stroke = r##"stroke="#3F5D38" stroke-width="2.5""##;
    for line in spec.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let (head, rest) = line.split_once(' ').unwrap_or((line, ""));
        if ["circle", "line", "polygon"].contains(&head) {
            let n: Vec<f64> = rest
                .split_whitespace()
                .map(|t| {
                    t.parse::<f64>()
                        .ok()
                        .filter(|v| v.is_finite())
                        .ok_or(format!("Неверное число: {t}"))
                })
                .collect::<Result<_, _>>()?;
            match (head, n.len()) {
                ("circle", 3) if n[2] > 0.0 => {
                    svg += &format!(
                        r#"<circle cx="{}" cy="{}" r="{}" {stroke}/>"#,
                        sx(n[0]),
                        sy(n[1]),
                        n[2] * 20.0
                    )
                }
                ("line", 4) => {
                    svg += &format!(
                        r#"<path d="M{} {}L{} {}" {stroke}/>"#,
                        sx(n[0]),
                        sy(n[1]),
                        sx(n[2]),
                        sy(n[3])
                    )
                }
                ("polygon", len) if len >= 6 && len % 2 == 0 => {
                    let pts: Vec<String> = n
                        .chunks(2)
                        .map(|c| format!("{},{}", sx(c[0]), sy(c[1])))
                        .collect();
                    svg += &format!(r#"<polygon points="{}" {stroke}/>"#, pts.join(" "));
                }
                _ => return Err(format!("Неверные параметры: {line}")),
            }
            continue;
        }
        let expr = line
            .strip_prefix("y")
            .and_then(|r| r.trim_start().strip_prefix('='))
            .unwrap_or(line);
        let mut d = String::new();
        let mut pen = false;
        for step in 0..=800 {
            let x = -10.0 + f64::from(step) * 0.025;
            let y = eval(expr, x)?;
            if y.is_finite() && y.abs() <= 12.0 {
                d += &format!("{}{:.2} {:.2}", if pen { "L" } else { "M" }, sx(x), sy(y));
                pen = true;
            } else {
                pen = false;
            }
        }
        svg += &format!(r#"<path d="{d}" {stroke}/>"#);
    }
    svg += "</svg>";
    Ok(svg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_with_precedence() {
        assert_eq!(eval("1+2*3", 0.0).unwrap(), 7.0);
        assert_eq!(eval("-x^2", 3.0).unwrap(), -9.0);
        assert_eq!(eval("sqrt(16)/2", 0.0).unwrap(), 2.0);
        assert!(eval("2+", 0.0).is_err());
        assert!(eval(&"(".repeat(5000), 0.0).is_err());
    }

    #[test]
    fn draws_shapes() {
        let svg = render("y = sin(x)\ncircle 0 0 3\npolygon 0 0 2 0 1 2").unwrap();
        assert!(svg.contains("<circle") && svg.contains("<polygon"));
        assert!(render("circle 1").is_err());
    }
}
