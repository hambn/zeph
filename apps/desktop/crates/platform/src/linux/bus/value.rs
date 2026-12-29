//! The values that messages carry.

#[derive(Debug, Clone, PartialEq)]
pub enum V {
    Byte(u8),
    Bool(bool),
    I16(i16),
    U16(u16),
    I32(i32),
    U32(u32),
    I64(i64),
    U64(u64),
    F64(f64),
    Str(String),
    Path(String),
    Sig(String),
    /// An index into the message's file descriptors.
    Fd(u32),
    /// The type of the elements, then the elements.
    Arr(String, Vec<V>),
    Struct(Vec<V>),
    Entry(Box<V>, Box<V>),
    Var(Box<V>),
}

impl V {
    pub(super) fn sig(&self) -> String {
        match self {
            V::Byte(_) => "y".into(),
            V::Bool(_) => "b".into(),
            V::I16(_) => "n".into(),
            V::U16(_) => "q".into(),
            V::I32(_) => "i".into(),
            V::U32(_) => "u".into(),
            V::I64(_) => "x".into(),
            V::U64(_) => "t".into(),
            V::F64(_) => "d".into(),
            V::Str(_) => "s".into(),
            V::Path(_) => "o".into(),
            V::Sig(_) => "g".into(),
            V::Fd(_) => "h".into(),
            V::Arr(e, _) => format!("a{e}"),
            V::Struct(v) => format!("({})", v.iter().map(V::sig).collect::<String>()),
            V::Entry(k, v) => format!("{{{}{}}}", k.sig(), v.sig()),
            V::Var(_) => "v".into(),
        }
    }

    /// The value itself, out of any variants around it.
    pub fn plain(&self) -> &V {
        match self {
            V::Var(v) => v.plain(),
            v => v,
        }
    }

    pub fn str(&self) -> &str {
        match self.plain() {
            V::Str(s) | V::Path(s) | V::Sig(s) => s,
            _ => "",
        }
    }

    pub fn num(&self) -> Option<f64> {
        Some(match self.plain() {
            V::Byte(v) => *v as f64,
            V::Bool(v) => *v as u8 as f64,
            V::I16(v) => *v as f64,
            V::U16(v) => *v as f64,
            V::I32(v) => *v as f64,
            V::U32(v) | V::Fd(v) => *v as f64,
            V::I64(v) => *v as f64,
            V::U64(v) => *v as f64,
            V::F64(v) => *v,
            _ => return None,
        })
    }

    pub fn list(&self) -> &[V] {
        match self.plain() {
            V::Arr(_, v) | V::Struct(v) => v,
            _ => &[],
        }
    }

    /// A value from a dictionary with text keys.
    pub fn get(&self, key: &str) -> Option<&V> {
        self.list().iter().find_map(|e| match e {
            V::Entry(k, v) if k.str() == key => Some(v.plain()),
            _ => None,
        })
    }
}

pub fn s(v: &str) -> V {
    V::Str(v.to_string())
}

pub fn var(v: V) -> V {
    V::Var(Box::new(v))
}

/// Named options, as most services take them.
pub fn options(v: Vec<(&str, V)>) -> V {
    V::Arr("{sv}".into(), v.into_iter().map(|(k, v)| V::Entry(Box::new(s(k)), Box::new(var(v)))).collect())
}
