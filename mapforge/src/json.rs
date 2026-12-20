//! Parser JSON mínimo sin dependencias (solo `std`) para los planes de
//! diseño generados por el sistema de IA o escritos a mano.

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Value>),
    Obj(Vec<(String, Value)>),
}

impl Value {
    pub fn parse(s: &str) -> Result<Value, String> {
        let mut p = Parser { b: s.as_bytes(), i: 0 };
        let v = p.value()?;
        p.ws();
        if p.i != p.b.len() {
            return Err(format!("texto sobrante tras el JSON en el byte {}", p.i));
        }
        Ok(v)
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Obj(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn get_any(&self, keys: &[&str]) -> Option<&Value> {
        keys.iter().find_map(|k| self.get(k))
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Num(n) => Some(*n),
            Value::Str(s) => s.trim().parse::<f64>().ok(),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        self.as_f64().filter(|n| n.is_finite()).map(|n| n.round() as i64)
    }

    pub fn as_u32(&self) -> Option<u32> {
        self.as_i64()
            .filter(|n| *n >= 0 && *n <= u32::MAX as i64)
            .map(|n| n as u32)
    }

    #[allow(dead_code)]
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_arr(&self) -> Option<&[Value]> {
        match self {
            Value::Arr(a) => Some(a),
            _ => None,
        }
    }

    pub fn as_obj(&self) -> Option<&[(String, Value)]> {
        match self {
            Value::Obj(o) => Some(o),
            _ => None,
        }
    }
}

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Parser<'a> {
    fn ws(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\n' | b'\r' | b'\t') {
            self.i += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }

    fn eat(&mut self, c: u8) -> bool {
        if self.peek() == Some(c) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    fn expect(&mut self, c: u8) -> Result<(), String> {
        if self.eat(c) {
            Ok(())
        } else {
            Err(format!("se esperaba '{}' en el byte {}", c as char, self.i))
        }
    }

    fn value(&mut self) -> Result<Value, String> {
        self.ws();
        match self.peek().ok_or_else(|| "JSON vacío o truncado".to_string())? {
            b'{' => self.object(),
            b'[' => self.array(),
            b'"' => Ok(Value::Str(self.string()?)),
            b't' => self.literal(b"true", Value::Bool(true)),
            b'f' => self.literal(b"false", Value::Bool(false)),
            b'n' => self.literal(b"null", Value::Null),
            b'-' | b'0'..=b'9' => self.number(),
            c => Err(format!("carácter inesperado '{}' en el byte {}", c as char, self.i)),
        }
    }

    fn literal(&mut self, lit: &[u8], val: Value) -> Result<Value, String> {
        if self.b.get(self.i..self.i + lit.len()) == Some(lit) {
            self.i += lit.len();
            Ok(val)
        } else {
            Err(format!("literal inválido en el byte {}", self.i))
        }
    }

    fn object(&mut self) -> Result<Value, String> {
        self.expect(b'{')?;
        let mut out = Vec::new();
        self.ws();
        if self.eat(b'}') {
            return Ok(Value::Obj(out));
        }
        loop {
            self.ws();
            if self.peek() != Some(b'"') {
                return Err(format!("se esperaba clave de objeto en el byte {}", self.i));
            }
            let key = self.string()?;
            self.ws();
            self.expect(b':')?;
            let val = self.value()?;
            // Última clave repetida gana (JSON habitual).
            if let Some(pos) = out.iter().position(|(k, _)| *k == key) {
                out[pos].1 = val;
            } else {
                out.push((key, val));
            }
            self.ws();
            if self.eat(b',') {
                continue;
            }
            self.expect(b'}')?;
            break;
        }
        Ok(Value::Obj(out))
    }

    fn array(&mut self) -> Result<Value, String> {
        self.expect(b'[')?;
        let mut out = Vec::new();
        self.ws();
        if self.eat(b']') {
            return Ok(Value::Arr(out));
        }
        loop {
            out.push(self.value()?);
            self.ws();
            if self.eat(b',') {
                continue;
            }
            self.expect(b']')?;
            break;
        }
        Ok(Value::Arr(out))
    }

    fn hex4(&mut self) -> Result<u32, String> {
        let mut v = 0u32;
        for _ in 0..4 {
            let c = self.peek().ok_or("escape \\u truncado")?;
            self.i += 1;
            let d = match c {
                b'0'..=b'9' => (c - b'0') as u32,
                b'a'..=b'f' => (c - b'a' + 10) as u32,
                b'A'..=b'F' => (c - b'A' + 10) as u32,
                _ => return Err("escape \\u inválido".into()),
            };
            v = v * 16 + d;
        }
        Ok(v)
    }

    fn string(&mut self) -> Result<String, String> {
        self.expect(b'"')?;
        let mut out = String::new();
        loop {
            let c = self.peek().ok_or("cadena JSON truncada")?;
            self.i += 1;
            match c {
                b'"' => break,
                b'\\' => {
                    let e = self.peek().ok_or("escape truncado")?;
                    self.i += 1;
                    match e {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let u = self.hex4()?;
                            if (0xD800..=0xDBFF).contains(&u) {
                                if !(self.eat(b'\\') && self.eat(b'u')) {
                                    return Err("surrogate alto sin pareja".into());
                                }
                                let lo = self.hex4()?;
                                if !(0xDC00..=0xDFFF).contains(&lo) {
                                    return Err("surrogate bajo inválido".into());
                                }
                                let cp = 0x10000 + ((u - 0xD800) << 10) + (lo - 0xDC00);
                                out.push(char::from_u32(cp).ok_or("código Unicode inválido")?);
                            } else {
                                out.push(char::from_u32(u).ok_or("código Unicode inválido")?);
                            }
                        }
                        _ => return Err(format!("escape desconocido '\\{}'", e as char)),
                    }
                }
                c if c < 0x20 => return Err("carácter de control sin escapar en cadena JSON".into()),
                _ => {
                    // Decodificación UTF-8 del byte actual y siguientes.
                    let start = self.i - 1;
                    let len = if c < 0x80 {
                        1
                    } else if c >> 5 == 0b110 {
                        2
                    } else if c >> 4 == 0b1110 {
                        3
                    } else if c >> 3 == 0b11110 {
                        4
                    } else {
                        return Err("UTF-8 inválido en cadena JSON".into());
                    };
                    if start + len > self.b.len() {
                        return Err("cadena UTF-8 truncada".into());
                    }
                    let s = std::str::from_utf8(&self.b[start..start + len])
                        .map_err(|_| "UTF-8 inválido en cadena JSON".to_string())?;
                    out.push_str(s);
                    self.i = start + len;
                }
            }
        }
        Ok(out)
    }

    fn number(&mut self) -> Result<Value, String> {
        let start = self.i;
        self.eat(b'-');
        if self.eat(b'0') {
            // 0 no puede llevar más dígitos (JSON estricto).
        } else {
            let d0 = self.i;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.i += 1;
            }
            if self.i == d0 {
                return Err(format!("número inválido en el byte {}", start));
            }
        }
        if self.eat(b'.') {
            let d0 = self.i;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.i += 1;
            }
            if self.i == d0 {
                return Err(format!("decimal inválido en el byte {}", start));
            }
        }
        if matches!(self.peek(), Some(b'e') | Some(b'E')) {
            self.i += 1;
            if matches!(self.peek(), Some(b'+') | Some(b'-')) {
                self.i += 1;
            }
            let d0 = self.i;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.i += 1;
            }
            if self.i == d0 {
                return Err(format!("exponente inválido en el byte {}", start));
            }
        }
        let txt = std::str::from_utf8(&self.b[start..self.i]).map_err(|_| "número inválido")?;
        let n: f64 = txt.parse().map_err(|_| format!("número inválido: '{}'", txt))?;
        if !n.is_finite() {
            return Err("número no finito".into());
        }
        Ok(Value::Num(n))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsea_objetos_arrays_y_escapes() {
        let v = Value::parse(
            r#" { "kind": "castle", "width": 48, "ratio": 0.75, "ok": true,
                 "features": ["towers", "flags"], "nada": null,
                 "texto": "l\u00ednea\n\"dos\" \uD83D\uDE00" } "#,
        )
        .unwrap();
        assert_eq!(v.get("kind").and_then(Value::as_str), Some("castle"));
        assert_eq!(v.get("width").and_then(Value::as_i64), Some(48));
        assert_eq!(v.get("ratio").and_then(Value::as_f64), Some(0.75));
        assert_eq!(v.get("ok").and_then(Value::as_bool), Some(true));
        let feats = v.get("features").and_then(Value::as_arr).unwrap();
        assert_eq!(feats.len(), 2);
        assert_eq!(feats[1].as_str(), Some("flags"));
        assert_eq!(v.get("nada"), Some(&Value::Null));
        assert_eq!(
            v.get("texto").and_then(Value::as_str),
            Some("línea\n\"dos\" 😀")
        );
        // Última clave repetida gana.
        let d = Value::parse(r#"{"a":1,"a":2}"#).unwrap();
        assert_eq!(d.get("a").and_then(Value::as_i64), Some(2));
        // Números en cadena (planes de IA a veces citan dimensiones).
        let s = Value::parse(r#"{"width":"64"}"#).unwrap();
        assert_eq!(s.get("width").and_then(Value::as_u32), Some(64));
    }

    #[test]
    fn rechaza_json_invalido() {
        for bad in [
            "",
            "{",
            "{\"a\":}",
            "{\"a\":1} basura",
            "[1,]",
            "\"sin cerrar",
            "tru",
            "01",
            "{\"a\": \"\\q\"}",
        ] {
            assert!(Value::parse(bad).is_err(), "debía fallar: {:?}", bad);
        }
    }
}
